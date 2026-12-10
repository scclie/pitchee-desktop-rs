//! immutable realtime sessions use the same anchored private-file rules as assessment history
use crate::{
    core::{LivePitch, SpectrumFrame},
    history::{HistoryStore, anchor, load_audio, private_directory, read_private, write_new},
    realtime::{Phase, Snapshot},
};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    sync::Arc,
};

const MAX_FRAMES: u64 = 64 * 1024 * 1024;
#[derive(Clone, Debug)]
pub struct LiveStore {
    root: PathBuf,
}
#[derive(Clone, Debug, PartialEq)]
pub struct LiveEntry {
    pub id: String,
    pub timestamp_ms: u64,
    pub duration_seconds: f64,
    pub mean_hz: Option<f64>,
    pub voiced_count: usize,
}
#[derive(Default)]
pub struct LiveListing {
    pub entries: Vec<LiveEntry>,
    pub warnings: Vec<String>,
}
pub struct SavedLive {
    pub entry: LiveEntry,
    pub data: Snapshot,
    pub audio_error: Option<String>,
}
#[derive(Clone)]
pub struct SaveAttempt {
    timestamp_ms: u64,
    published: Option<(PathBuf, String)>,
}
impl SaveAttempt {
    pub fn new(timestamp_ms: u64) -> Self {
        Self {
            timestamp_ms,
            published: None,
        }
    }
}
fn other(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn valid_id(id: &str) -> bool {
    id.starts_with("live-")
        && id.len() > 5
        && id.len() < 96
        && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}

impl LiveStore {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }
    pub fn save(&self, data: &Snapshot, attempt: &mut SaveAttempt) -> io::Result<LiveEntry> {
        validate(data)?;
        let audio = data
            .audio
            .as_ref()
            .ok_or_else(|| other("session audio is unavailable"))?;
        audio.validate().map_err(other)?;
        if matches!(
            data.phase,
            Phase::Starting | Phase::Recording | Phase::Pausing
        ) {
            return Err(other("pause the session before saving"));
        }
        let duration =
            audio.samples.len() as f64 / f64::from(audio.sample_rate) / f64::from(audio.channels);
        if (duration - data.elapsed).abs() > 0.000001 {
            return Err(other("session duration does not match its audio"));
        }
        if let Some((root, id)) = &attempt.published {
            if root != &self.root {
                return Err(other("a published session is bound to its original store"));
            }
            let loaded = self.load(id)?;
            let saved = loaded
                .data
                .audio
                .as_ref()
                .ok_or_else(|| other("published audio is unavailable"))?;
            if loaded.entry.timestamp_ms != attempt.timestamp_ms
                || loaded.data.pitch != data.pitch
                || loaded.data.spectra != data.spectra
                || loaded.data.error != data.error
                || saved.samples != audio.samples
                || saved.sample_rate != audio.sample_rate
                || saved.channels != audio.channels
            {
                return Err(other("published session does not match this save attempt"));
            }
            let root = HistoryStore::new(self.root.clone()).directory(false)?;
            private_directory(&anchor(&root).join(id))?.sync_all()?;
            root.sync_all()?;
            return Ok(loaded.entry);
        }
        let frames = encode(data)?;
        let root = HistoryStore::new(self.root.clone()).directory(true)?;
        let stage = tempfile::Builder::new()
            .prefix("live-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in(anchor(&root))?;
        let id = stage
            .path()
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| other("invalid session id"))?
            .to_owned();
        audio.save(&stage.path().join("audio.wav")).map_err(other)?;
        write_new(&stage.path().join("frames.json"), &frames)?;
        let (mean, count) = mean_pitch(data);
        let summary = json!({"version":1,"timestamp_ms":attempt.timestamp_ms,"duration_seconds":duration.to_string(),"mean_hz":mean.map(|value| value.to_string()),"voiced_count":count});
        let mut commit = tempfile::Builder::new()
            .prefix(".session-")
            .permissions(fs::Permissions::from_mode(0o600))
            .tempfile_in(stage.path())?;
        commit.write_all(&serde_json::to_vec(&summary).map_err(other)?)?;
        commit.as_file().sync_all()?;
        private_directory(stage.path())?.sync_all()?;
        commit
            .persist_noclobber(stage.path().join("session.json"))
            .map_err(|e| e.error)?;
        let kept = stage.keep();
        attempt.published = Some((self.root.clone(), id.clone()));
        private_directory(&kept)?.sync_all()?;
        root.sync_all()?;
        decode_entry(&id, &summary)
    }
    pub fn list(&self) -> io::Result<LiveListing> {
        let root = match HistoryStore::new(self.root.clone()).directory(false) {
            Ok(root) => root,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(LiveListing::default());
            }
            Err(error) => return Err(error),
        };
        let mut listing = LiveListing::default();
        for item in fs::read_dir(anchor(&root))? {
            let item = item?;
            let Some(id) = item.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if !valid_id(&id) {
                continue;
            }
            let entry = (|| {
                let directory = private_directory(&item.path())?;
                let bytes = match read_private(&anchor(&directory).join("session.json"), 8192) {
                    Ok(bytes) => bytes,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
                    Err(error) => return Err(error),
                };
                decode_entry(&id, &serde_json::from_slice(&bytes).map_err(other)?).map(Some)
            })();
            match entry {
                Ok(Some(entry)) => listing.entries.push(entry),
                Ok(None) => {}
                Err(error) => listing.warnings.push(format!("{id}: {error}")),
            }
        }
        listing.entries.sort_by(|a, b| {
            b.timestamp_ms
                .cmp(&a.timestamp_ms)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(listing)
    }
    pub fn load(&self, id: &str) -> io::Result<SavedLive> {
        if !valid_id(id) {
            return Err(other("invalid session id"));
        }
        let root = HistoryStore::new(self.root.clone()).directory(false)?;
        let directory = private_directory(&anchor(&root).join(id))?;
        let path = anchor(&directory);
        let entry = decode_entry(
            id,
            &serde_json::from_slice(&read_private(&path.join("session.json"), 8192)?)
                .map_err(other)?,
        )?;
        let mut data = decode(
            &read_private(&path.join("frames.json"), MAX_FRAMES)?,
            entry.duration_seconds,
        )?;
        let (mean, count) = mean_pitch(&data);
        if mean != entry.mean_hz || count != entry.voiced_count {
            return Err(other("session summary does not match its native frames"));
        }
        let audio = load_audio(&path.join("audio.wav")).and_then(|audio| {
            let duration = audio.samples.len() as f64
                / f64::from(audio.sample_rate)
                / f64::from(audio.channels);
            if (duration - entry.duration_seconds).abs() > 0.000001 {
                return Err(other("saved audio duration does not match the session"));
            }
            Ok(audio)
        });
        let audio_error = match audio {
            Ok(audio) => {
                data.audio = Some(Arc::new(audio));
                None
            }
            Err(error) => Some(error.to_string()),
        };
        Ok(SavedLive {
            entry,
            data,
            audio_error,
        })
    }
}

pub fn mean_pitch(data: &Snapshot) -> (Option<f64>, usize) {
    let values = data
        .pitch
        .iter()
        .filter_map(|frame| frame.hz)
        .map(f64::from)
        .collect::<Vec<_>>();
    (
        (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64),
        values.len(),
    )
}

fn validate(data: &Snapshot) -> io::Result<()> {
    if !data.elapsed.is_finite()
        || !(0. ..=120.).contains(&data.elapsed)
        || data.elapsed == 0.
        || data.pitch.len() > 65536
        || data.spectra.len() > 2048
        || data.error.as_ref().is_some_and(|text| text.len() > 8192)
    {
        return Err(other("invalid realtime session bounds"));
    }
    let mut previous = 0.;
    for frame in &data.pitch {
        if !frame.seconds.is_finite()
            || frame.seconds < previous
            || frame.seconds > data.elapsed + 1.
            || !frame.confidence.is_finite()
            || !(0. ..=1.).contains(&frame.confidence)
            || frame
                .hz
                .is_some_and(|hz| !hz.is_finite() || !(0. ..=8000.).contains(&hz) || hz == 0.)
        {
            return Err(other("invalid realtime pitch frame"));
        }
        previous = frame.seconds;
    }
    previous = 0.;
    for frame in &data.spectra {
        if !frame.seconds.is_finite()
            || frame.seconds < previous
            || frame.seconds > data.elapsed + 1.
            || frame.magnitudes.is_empty()
            || frame
                .first_bin
                .checked_add(frame.magnitudes.len())
                .is_none_or(|end| end > 2049)
            || !frame.bin_hz.is_finite()
            || frame.bin_hz <= 0.
            || frame.bin_hz > 8000.
            || !frame.magnitudes.iter().all(|db| db.is_finite())
            || ![frame.peak_hz, frame.centroid_hz, frame.rolloff_hz]
                .iter()
                .all(|hz| hz.is_finite() && (0. ..=8000.).contains(hz))
            || !frame.flatness.is_finite()
            || !(0. ..=1.).contains(&frame.flatness)
        {
            return Err(other("invalid realtime spectrum frame"));
        }
        previous = frame.seconds;
    }
    Ok(())
}
fn encode(data: &Snapshot) -> io::Result<Vec<u8>> {
    // Rust decimal strings preserve f64 bits without changing legacy assessment JSON parsing
    let value = json!({"version":1,"error":data.error,"pitch":data.pitch.iter().map(|frame| json!([frame.seconds.to_string(), frame.hz, frame.confidence])).collect::<Vec<_>>(),"spectra":data.spectra.iter().map(|frame| json!({"seconds":frame.seconds.to_string(),"magnitudes":frame.magnitudes,"first_bin":frame.first_bin,"bin_hz":frame.bin_hz,"peak_hz":frame.peak_hz,"centroid_hz":frame.centroid_hz,"rolloff_hz":frame.rolloff_hz,"flatness":frame.flatness})).collect::<Vec<_>>()});
    let bytes = serde_json::to_vec(&value).map_err(other)?;
    if bytes.len() as u64 > MAX_FRAMES {
        return Err(other("realtime session exceeds storage size limit"));
    }
    Ok(bytes)
}
fn number(value: &Value) -> io::Result<f64> {
    value
        .as_f64()
        .filter(|n| n.is_finite())
        .ok_or_else(|| other("invalid session number"))
}
fn precise_number(value: &Value) -> io::Result<f64> {
    value
        .as_str()
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|value| value.is_finite())
        .ok_or_else(|| other("invalid exact session number"))
}
fn count(value: &Value) -> io::Result<usize> {
    usize::try_from(
        value
            .as_u64()
            .ok_or_else(|| other("invalid session count"))?,
    )
    .map_err(other)
}
fn optional_number(value: &Value) -> io::Result<Option<f64>> {
    if value.is_null() {
        Ok(None)
    } else {
        number(value).map(Some)
    }
}
fn decode_entry(id: &str, value: &Value) -> io::Result<LiveEntry> {
    if value["version"].as_u64() != Some(1) {
        return Err(other("unsupported realtime history version"));
    }
    let duration = precise_number(&value["duration_seconds"])?;
    let mean_hz = if value["mean_hz"].is_null() {
        None
    } else {
        Some(precise_number(&value["mean_hz"])?)
    };
    let voiced_count = count(&value["voiced_count"])?;
    if duration <= 0.
        || duration > 120.
        || mean_hz.is_some_and(|hz| hz <= 0. || hz > 8000.)
        || voiced_count > 65536
        || (voiced_count == 0) != mean_hz.is_none()
    {
        return Err(other("invalid realtime session summary"));
    }
    Ok(LiveEntry {
        id: id.to_owned(),
        timestamp_ms: value["timestamp_ms"]
            .as_u64()
            .ok_or_else(|| other("invalid session timestamp"))?,
        duration_seconds: duration,
        mean_hz,
        voiced_count,
    })
}
fn decode(bytes: &[u8], duration: f64) -> io::Result<Snapshot> {
    let value: Value = serde_json::from_slice(bytes).map_err(other)?;
    if value["version"].as_u64() != Some(1) {
        return Err(other("unsupported realtime frame version"));
    }
    let rows = value["pitch"]
        .as_array()
        .filter(|rows| rows.len() <= 65536)
        .ok_or_else(|| other("invalid pitch frame list"))?;
    let mut pitch = Vec::new();
    for row in rows {
        if row.as_array().is_none_or(|row| row.len() != 3) {
            return Err(other("invalid pitch frame row"));
        }
        pitch.push(LivePitch {
            seconds: precise_number(&row[0])?,
            hz: optional_number(&row[1])?.map(|hz| hz as f32),
            confidence: number(&row[2])? as f32,
        });
    }
    let rows = value["spectra"]
        .as_array()
        .filter(|rows| rows.len() <= 2048)
        .ok_or_else(|| other("invalid spectrum frame list"))?;
    let mut spectra = Vec::new();
    for row in rows {
        let values = row["magnitudes"]
            .as_array()
            .filter(|values| values.len() <= 2049)
            .ok_or_else(|| other("invalid spectrum bins"))?;
        spectra.push(Arc::new(SpectrumFrame {
            seconds: precise_number(&row["seconds"])?,
            first_bin: count(&row["first_bin"])?,
            bin_hz: number(&row["bin_hz"])? as f32,
            peak_hz: number(&row["peak_hz"])? as f32,
            centroid_hz: number(&row["centroid_hz"])? as f32,
            rolloff_hz: number(&row["rolloff_hz"])? as f32,
            flatness: number(&row["flatness"])? as f32,
            magnitudes: values
                .iter()
                .map(|value| number(value).map(|value| value as f32))
                .collect::<io::Result<Vec<_>>>()?,
        }));
    }
    let error = if value["error"].is_null() {
        None
    } else {
        Some(
            value["error"]
                .as_str()
                .ok_or_else(|| other("invalid session error"))?
                .to_owned(),
        )
    };
    let data = Snapshot {
        phase: Phase::Finished,
        elapsed: duration,
        pitch,
        spectra,
        error,
        audio: None,
    };
    validate(&data)?;
    Ok(data)
}
