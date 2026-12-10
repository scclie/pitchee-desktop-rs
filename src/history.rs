//! private records, ancestors and other processes of the same user are trusted
use crate::{
    recording::{Recording, recording_path},
    result::AnalysisResult,
};
use serde_json::{Value, json};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    sync::Arc,
};

const MAX_JSON: u64 = 16 * 1024 * 1024;
const MAX_WAV: u64 = 512 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct HistoryStore {
    root: PathBuf,
}

#[derive(Clone, Debug)]
pub struct HistoryEntry {
    pub pinned: bool,
    pub id: String,
    pub timestamp_ms: u64,
    pub duration_seconds: f64,
    pub score: f64,
    pub timbre: f64,
    pub naturalness: f64,
    pub mean_hz: Option<f64>,
    pub variation_hz: Option<f64>,
    pub profile: String,
}

#[derive(Default, Debug)]
pub struct HistoryListing {
    pub entries: Vec<HistoryEntry>,
    pub warnings: Vec<String>,
}

#[derive(Default)]
pub struct OpenedDays {
    pub days: Vec<crate::calendar::LocalDate>,
    pub warnings: Vec<String>,
}

pub struct SavedAnalysis {
    pub entry: HistoryEntry,
    pub result: AnalysisResult,
    pub audio: Option<Arc<Recording>>,
    pub audio_error: Option<String>,
}

impl HistoryStore {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }
    pub fn from_environment() -> io::Result<Self> {
        Ok(Self::new(
            recording_path().map_err(other)?.with_file_name("history"),
        ))
    }

    pub fn live_store(&self) -> crate::live_history::LiveStore {
        crate::live_history::LiveStore::new(self.root.join("realtime"))
    }

    fn entry_directory(&self, id: &str) -> io::Result<File> {
        if !valid_id(id) {
            return Err(other("invalid history id"));
        }
        let root = self.directory(false)?;
        private_directory(&anchor(&root).join(id))
    }

    pub fn set_pinned(&self, id: &str, pinned: bool) -> io::Result<()> {
        let directory = self.entry_directory(id)?;
        let path = anchor(&directory);
        require_live(&path)?;
        decode_entry(
            id,
            &serde_json::from_slice(&read_private(&path.join("entry.json"), MAX_JSON)?)
                .map_err(other)?,
        )?;
        let mut document = pin_document(&path)?;
        document["pinned"] = json!(pinned);
        publish_state(&directory, "pin.json", &document, false)?;
        // deletion wins even if a pin writer published while cleanup was in flight
        require_live(&path)
    }

    /// commit the tombstone before removing only known files, retry completes partial cleanup
    /// keep the directory and unrelated files, never recursively traverse a saved record
    pub fn delete(&self, id: &str) -> io::Result<()> {
        let directory = self.entry_directory(id)?;
        let path = anchor(&directory);
        let deleted = is_deleted(&path)?;
        if !deleted {
            decode_entry(
                id,
                &serde_json::from_slice(&read_private(&path.join("entry.json"), MAX_JSON)?)
                    .map_err(other)?,
            )?;
        }
        for (name, limit) in [
            ("audio.wav", MAX_WAV),
            ("result.json", MAX_JSON),
            ("entry.json", MAX_JSON),
            ("pin.json", 4096),
        ] {
            match private_file(&path.join(name), limit) {
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        if !deleted {
            match publish_state(
                &directory,
                "deleted.json",
                &json!({"version":1,"deleted":true}),
                true,
            ) {
                Ok(()) => {}
                Err(error)
                    if error.kind() == io::ErrorKind::AlreadyExists && is_deleted(&path)? => {}
                Err(error) => return Err(error),
            }
        }
        cleanup_deleted(&directory)
    }

    /// one immutable file per local date avoids cross-instance read-modify-write races
    pub fn record_opened_day(&self, timestamp: u64) -> io::Result<crate::calendar::LocalDate> {
        let day = crate::calendar::local_date(timestamp)?;
        if !day.valid() {
            return Err(other("unsupported activity date"));
        }
        let directory = self.directory(true)?;
        let root = anchor(&directory);
        let path = root.join(day_filename(day));
        match read_private(&path, 4096) {
            Ok(bytes) => {
                if decode_day(&bytes)? != day {
                    return Err(other("activity date mismatch"));
                }
                return Ok(day);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let bytes = serde_json::to_vec(
            &json!({"version":1,"year":day.year,"month":day.month,"day":day.day}),
        )
        .map_err(other)?;
        let mut file = tempfile::Builder::new()
            .prefix(".opened-")
            .permissions(fs::Permissions::from_mode(0o600))
            .tempfile_in(root)?;
        file.write_all(&bytes)?;
        file.as_file().sync_all()?;
        match file.persist_noclobber(&path) {
            Ok(_) => directory.sync_all()?,
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
                if decode_day(&read_private(&path, 4096)?)? != day {
                    return Err(other("activity date mismatch"));
                }
            }
            Err(error) => return Err(error.error),
        }
        Ok(day)
    }

    pub fn opened_days(&self) -> io::Result<OpenedDays> {
        let directory = match self.directory(false) {
            Ok(directory) => directory,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(OpenedDays::default());
            }
            Err(error) => return Err(error),
        };
        let mut listing = OpenedDays::default();
        for item in fs::read_dir(anchor(&directory))? {
            let item = item?;
            let name = item.file_name().to_string_lossy().into_owned();
            if !name.starts_with("opened-") || !name.ends_with(".json") {
                continue;
            }
            let day = read_private(&item.path(), 4096).and_then(|bytes| decode_day(&bytes));
            match day {
                Ok(day) if day_filename(day) == name => listing.days.push(day),
                Ok(_) => listing
                    .warnings
                    .push(format!("{name}: activity date mismatch")),
                Err(error) => listing.warnings.push(format!("{name}: {error}")),
            }
        }
        listing.days.sort();
        listing.days.dedup();
        Ok(listing)
    }
    pub(crate) fn directory(&self, create: bool) -> io::Result<File> {
        let mut missing = Vec::new();
        if create {
            let mut path = self.root.as_path();
            while let Err(error) = fs::metadata(path) {
                if error.kind() != io::ErrorKind::NotFound {
                    return Err(error);
                }
                missing.push(path.to_path_buf());
                path = path
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .unwrap_or(Path::new("."));
            }
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&self.root)?;
        }
        let directory = private_directory(&self.root)?;
        // new directory entries need their parents synced, not just the record contents
        for path in missing.into_iter().rev() {
            let parent = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            File::open(parent)?.sync_all()?;
        }
        Ok(directory)
    }

    /// metadata is published last, failed writes only clean up their own fresh directory
    /// no retention pruning or timestamp-based overwrite can discard an older recording
    pub fn append(
        &self,
        result: &AnalysisResult,
        audio: &Recording,
        timestamp_ms: u64,
    ) -> io::Result<HistoryEntry> {
        self.append_retrying(result, audio, timestamp_ms, &mut None)
    }

    /// retain a published id across in-memory retries after a directory-sync failure
    pub(crate) fn append_retrying(
        &self,
        result: &AnalysisResult,
        audio: &Recording,
        timestamp_ms: u64,
        published: &mut Option<String>,
    ) -> io::Result<HistoryEntry> {
        if let Some(id) = published {
            let loaded = self.load(id)?;
            let saved_audio = loaded
                .audio
                .ok_or_else(|| other("published history audio is unavailable"))?;
            if loaded.entry.timestamp_ms != timestamp_ms
                || loaded.result != *result
                || saved_audio.samples != audio.samples
                || saved_audio.sample_rate != audio.sample_rate
                || saved_audio.channels != audio.channels
            {
                return Err(other(
                    "published history record does not match this save attempt",
                ));
            }
            self.entry_directory(id)?.sync_all()?;
            self.directory(false)?.sync_all()?;
            return Ok(loaded.entry);
        }
        let decoded = AnalysisResult::parse(&result.raw_json).map_err(other)?;
        audio.validate().map_err(other)?;
        if result.raw_json.len() as u64 > MAX_JSON || audio.samples.len() as u64 * 4 + 68 > MAX_WAV
        {
            return Err(other("recording exceeds history size limits"));
        }
        if decoded != *result {
            return Err(other("result fields do not match native JSON"));
        }
        let root = self.directory(true)?;
        let anchor = anchor(&root);
        let stage = tempfile::Builder::new()
            .prefix("record-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in(&anchor)?;
        let id = stage
            .path()
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| other("invalid history id"))?
            .to_owned();
        audio.save(&stage.path().join("audio.wav")).map_err(other)?;
        write_new(
            &stage.path().join("result.json"),
            result.raw_json.as_bytes(),
        )?;
        let duration =
            audio.samples.len() as f64 / f64::from(audio.channels) / f64::from(audio.sample_rate);
        let metadata = json!({"version":1,"timestamp_ms":timestamp_ms,"duration_seconds":duration,
            "score":result.composite,"timbre":result.vfp,"naturalness":result.naturalness,"mean_hz":result.mean_hz,"profile":result.score_profile,
            "variation_hz":read_variation(&result.raw_json)});
        let bytes = serde_json::to_vec(&metadata).map_err(other)?;
        let mut commit = tempfile::Builder::new()
            .prefix(".entry-")
            .permissions(fs::Permissions::from_mode(0o600))
            .tempfile_in(stage.path())?;
        commit.write_all(&bytes)?;
        commit.as_file().sync_all()?;
        private_directory(stage.path())?.sync_all()?;
        commit
            .persist_noclobber(stage.path().join("entry.json"))
            .map_err(|e| e.error)?;
        let kept = stage.keep();
        *published = Some(id.clone());
        // after publication, sync errors leave the committed record intact for recovery
        private_directory(&kept)?.sync_all()?;
        root.sync_all()?;
        decode_entry(&id, &metadata)
    }

    /// resume only committed deletions, then list the remaining live records
    pub fn list(&self) -> io::Result<HistoryListing> {
        let root = match self.directory(false) {
            Ok(root) => root,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(HistoryListing::default()),
            Err(e) => return Err(e),
        };
        let mut listing = HistoryListing::default();
        for item in fs::read_dir(anchor(&root))? {
            let item = item?;
            let Some(id) = item.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if !valid_id(&id) {
                continue;
            }
            let loaded = (|| {
                let directory = private_directory(&item.path())?;
                if is_deleted(&anchor(&directory))? {
                    // a persisted confirmation survives process exit, finish only that bound directory
                    cleanup_deleted(&directory)?;
                    return Ok(None);
                }
                let path = anchor(&directory).join("entry.json");
                let bytes = match read_private(&path, MAX_JSON) {
                    Ok(bytes) => bytes,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
                    Err(e) => return Err(e),
                };
                let value = serde_json::from_slice(&bytes).map_err(other)?;
                let mut entry = decode_entry(&id, &value)?;
                match pin_document(&anchor(&directory)) {
                    Ok(document) => entry.pinned = document["pinned"].as_bool().unwrap_or(false),
                    Err(error) => listing
                        .warnings
                        .push(format!("{id}: could not read pin: {error}")),
                }
                if value.get("variation_hz").is_none() {
                    entry.variation_hz =
                        read_private(&anchor(&directory).join("result.json"), MAX_JSON)
                            .ok()
                            .and_then(|bytes| String::from_utf8(bytes).ok())
                            .and_then(|text| read_variation(&text));
                }
                Ok(Some(entry))
            })();
            match loaded {
                Ok(Some(entry)) => listing.entries.push(entry),
                Ok(None) => {}
                Err(error) => listing.warnings.push(format!("{id}: {error}")),
            }
        }
        listing.entries.sort_by(|a, b| {
            b.pinned.cmp(&a.pinned).then_with(|| {
                b.timestamp_ms
                    .cmp(&a.timestamp_ms)
                    .then_with(|| a.id.cmp(&b.id))
            })
        });
        Ok(listing)
    }

    pub fn load(&self, id: &str) -> io::Result<SavedAnalysis> {
        if !valid_id(id) {
            return Err(other("invalid history id"));
        }
        let root = self.directory(false)?;
        let directory = private_directory(&anchor(&root).join(id))?;
        let path = anchor(&directory);
        require_live(&path)?;
        let mut entry = decode_entry(
            id,
            &serde_json::from_slice(&read_private(&path.join("entry.json"), MAX_JSON)?)
                .map_err(other)?,
        )?;
        entry.pinned = pin_document(&path)
            .ok()
            .and_then(|document| document["pinned"].as_bool())
            .unwrap_or(false);
        let text =
            String::from_utf8(read_private(&path.join("result.json"), MAX_JSON)?).map_err(other)?;
        let result = AnalysisResult::parse(&text).map_err(other)?;
        if entry.variation_hz.is_none() {
            entry.variation_hz = read_variation(&text);
        }
        if entry.score != result.composite
            || entry.timbre != result.vfp
            || entry.naturalness != result.naturalness
            || entry.mean_hz != result.mean_hz
            || entry.profile != result.score_profile
        {
            return Err(other("history metadata does not match the saved result"));
        }
        let audio = load_audio(&path.join("audio.wav"));
        let (audio, audio_error) = match audio {
            Ok(audio) => (Some(Arc::new(audio)), None),
            Err(error) => (None, Some(error.to_string())),
        };
        Ok(SavedAnalysis {
            entry,
            result,
            audio,
            audio_error,
        })
    }
}

fn valid_id(id: &str) -> bool {
    id.starts_with("record-")
        && id.len() > 7
        && id.len() < 96
        && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}

fn is_deleted(path: &Path) -> io::Result<bool> {
    let bytes = match read_private(&path.join("deleted.json"), 4096) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    let value: Value = serde_json::from_slice(&bytes).map_err(other)?;
    if value["version"].as_u64() == Some(1) && value["deleted"].as_bool() == Some(true) {
        Ok(true)
    } else {
        Err(other("invalid history deletion marker"))
    }
}
fn require_live(path: &Path) -> io::Result<()> {
    if is_deleted(path)? {
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            "history record was deleted",
        ))
    } else {
        Ok(())
    }
}

fn cleanup_deleted(directory: &File) -> io::Result<()> {
    let path = anchor(directory);
    if !is_deleted(&path)? {
        return Err(other("history deletion was not committed"));
    }
    for (name, limit) in [
        ("audio.wav", MAX_WAV),
        ("result.json", MAX_JSON),
        ("entry.json", MAX_JSON),
        ("pin.json", 4096),
    ] {
        match private_file(&path.join(name), limit) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    directory.sync_all()?;
    for name in ["audio.wav", "result.json", "entry.json", "pin.json"] {
        // unlink removes the entry itself, a raced-in symlink is never followed
        match fs::remove_file(path.join(name)) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    directory.sync_all()
}
fn pin_document(path: &Path) -> io::Result<Value> {
    let bytes = match read_private(&path.join("pin.json"), 4096) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(json!({"version":1,"pinned":false}));
        }
        Err(error) => return Err(error),
    };
    let value: Value = serde_json::from_slice(&bytes).map_err(other)?;
    if value["version"].as_u64() != Some(1) || value["pinned"].as_bool().is_none() {
        return Err(other("invalid history pin state"));
    }
    Ok(value)
}
fn publish_state(directory: &File, name: &str, value: &Value, noclobber: bool) -> io::Result<()> {
    let path = anchor(directory);
    let mut file = tempfile::Builder::new()
        .prefix(".state-")
        .permissions(fs::Permissions::from_mode(0o600))
        .tempfile_in(&path)?;
    let bytes = serde_json::to_vec(value).map_err(other)?;
    if bytes.len() > 4096 {
        return Err(other("history state exceeds size limit"));
    }
    file.write_all(&bytes)?;
    file.as_file().sync_all()?;
    if noclobber {
        file.persist_noclobber(path.join(name))
            .map_err(|error| error.error)?;
    } else {
        file.persist(path.join(name)).map_err(|error| error.error)?;
    }
    directory.sync_all()
}

fn day_filename(day: crate::calendar::LocalDate) -> String {
    format!(
        "opened-{:04}-{:02}-{:02}.json",
        day.year, day.month, day.day
    )
}
fn decode_day(bytes: &[u8]) -> io::Result<crate::calendar::LocalDate> {
    let value: Value = serde_json::from_slice(bytes).map_err(other)?;
    if value["version"].as_u64() != Some(1) {
        return Err(other("unsupported activity version"));
    }
    let day = crate::calendar::LocalDate {
        year: value["year"]
            .as_i64()
            .and_then(|v| i32::try_from(v).ok())
            .ok_or_else(|| other("invalid activity year"))?,
        month: value["month"]
            .as_u64()
            .and_then(|v| u8::try_from(v).ok())
            .ok_or_else(|| other("invalid activity month"))?,
        day: value["day"]
            .as_u64()
            .and_then(|v| u8::try_from(v).ok())
            .ok_or_else(|| other("invalid activity day"))?,
    };
    if !day.valid() {
        return Err(other("invalid activity date"));
    }
    Ok(day)
}
fn other(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}
pub(crate) fn anchor(directory: &File) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd()))
}
pub(crate) fn private_directory(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
        .open(path)?;
    if file.metadata()?.mode() & 0o7777 != 0o700 {
        return Err(other("history directory must be private with mode 0700"));
    }
    Ok(file)
}
fn private_file(path: &Path, limit: u64) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.mode() & 0o7777 != 0o600 || meta.nlink() != 1 || meta.len() > limit {
        return Err(other(
            "history file must be a bounded private regular file with mode 0600",
        ));
    }
    Ok(file)
}
pub(crate) fn read_private(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    private_file(path, limit)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(other("history file exceeds size limit"));
    }
    Ok(bytes)
}
pub(crate) fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}
fn decode_entry(id: &str, value: &Value) -> io::Result<HistoryEntry> {
    if value["version"].as_u64() != Some(1) {
        return Err(other("unsupported history version"));
    }
    let number = |name| {
        value[name]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| other("invalid history metric"))
    };
    let score = |name| {
        number(name).and_then(|v| {
            if v <= 100. {
                Ok(v)
            } else {
                Err(other("invalid history score"))
            }
        })
    };
    Ok(HistoryEntry {
        pinned: false,
        id: id.into(),
        timestamp_ms: value["timestamp_ms"]
            .as_u64()
            .ok_or_else(|| other("invalid history timestamp"))?,
        duration_seconds: number("duration_seconds")?,
        score: score("score")?,
        timbre: score("timbre")?,
        naturalness: score("naturalness")?,
        mean_hz: if value["mean_hz"].is_null() {
            None
        } else {
            Some(number("mean_hz")?)
        },
        variation_hz: if value["variation_hz"].is_null() {
            None
        } else {
            Some(number("variation_hz")?)
        },
        profile: value["profile"]
            .as_str()
            .ok_or_else(|| other("invalid history profile"))?
            .into(),
    })
}
pub(crate) fn load_audio(path: &Path) -> io::Result<Recording> {
    let mut reader = hound::WavReader::new(private_file(path, MAX_WAV)?).map_err(other)?;
    let spec = reader.spec();
    if spec.sample_format != hound::SampleFormat::Float
        || spec.bits_per_sample != 32
        || u64::from(reader.len()) * 4 > MAX_WAV
    {
        return Err(other("unsupported saved audio format"));
    }
    let mut samples = Vec::new();
    samples
        .try_reserve_exact(reader.len() as usize)
        .map_err(other)?;
    for sample in reader.samples::<f32>() {
        samples.push(sample.map_err(other)?);
    }
    let audio = Recording {
        samples,
        sample_rate: spec.sample_rate,
        channels: spec.channels,
    };
    audio.validate().map_err(other)?;
    Ok(audio)
}

pub fn format_timestamp(milliseconds: u64) -> String {
    crate::calendar::format_local(milliseconds)
        .unwrap_or_else(|_| format_timestamp_utc(milliseconds))
}

fn read_variation(raw: &str) -> Option<f64> {
    serde_json::from_str::<Value>(raw)
        .ok()?
        .pointer("/f0/standard_deviation_hz")?
        .as_f64()
        .filter(|v| v.is_finite() && *v >= 0.)
}

/// explicit fallback for timestamps the system calendar cannot represent
pub fn format_timestamp_utc(milliseconds: u64) -> String {
    let seconds = milliseconds / 1000;
    let z = (seconds / 86400) as i64 + 719468;
    let era = z / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        seconds / 3600 % 24,
        seconds / 60 % 60
    )
}
