use std::{
    error::Error,
    fmt,
    fs::{self, File},
    io::{self, BufWriter},
    os::{
        fd::IntoRawFd,
        unix::fs::{DirBuilderExt, PermissionsExt},
    },
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub struct Recording {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub channels: u16,
}

#[derive(Debug)]
pub enum RecordingError {
    Invalid(&'static str),
    MissingHome,
    UnsafeDirectory,
    Io(io::Error),
    Wav(hound::Error),
}

impl fmt::Display for RecordingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(reason) => write!(f, "invalid recording: {reason}"),
            Self::MissingHome => write!(
                f,
                "no absolute data directory or home directory is available"
            ),
            Self::UnsafeDirectory => write!(
                f,
                "recording directory must be a real directory with mode 0700"
            ),
            Self::Io(error) => write!(f, "could not save recording: {error}"),
            Self::Wav(error) => write!(f, "could not write recording wav: {error}"),
        }
    }
}

impl Error for RecordingError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Wav(error) => Some(error),
            _ => None,
        }
    }
}

impl Recording {
    pub fn validate(&self) -> Result<(), RecordingError> {
        if self.samples.is_empty() {
            return Err(RecordingError::Invalid("no samples"));
        }
        let block_align = self
            .channels
            .checked_mul(4)
            .filter(|&bytes| bytes != 0)
            .ok_or(RecordingError::Invalid(
                "channels do not fit a float32 wav frame",
            ))?;
        if self.sample_rate == 0
            || self
                .sample_rate
                .checked_mul(u32::from(block_align))
                .is_none()
        {
            return Err(RecordingError::Invalid(
                "sample rate does not fit a float32 wav header",
            ));
        }
        if !self
            .samples
            .len()
            .is_multiple_of(usize::from(self.channels))
        {
            return Err(RecordingError::Invalid("incomplete frame"));
        }
        if self
            .samples
            .iter()
            .any(|sample| !sample.is_finite() || !(-1.0..=1.0).contains(sample))
        {
            return Err(RecordingError::Invalid(
                "samples must be finite and between -1 and 1",
            ));
        }
        // hound's float32 header has 60 bytes inside the RIFF size, before sample data
        if u32::try_from(self.samples.len())
            .ok()
            .and_then(|len| len.checked_mul(4))
            .and_then(|bytes| bytes.checked_add(60))
            .is_none()
        {
            return Err(RecordingError::Invalid(
                "sample data exceeds the wav size limit",
            ));
        }
        Ok(())
    }

    /// the immediate parent must be private and not a symlink. ancestors are trusted
    /// caller-supplied paths, with no isolation from other processes of the same user
    pub fn save(&self, path: &Path) -> Result<(), RecordingError> {
        self.validate()?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(parent)
            .map_err(RecordingError::Io)?;
        let metadata = fs::symlink_metadata(parent).map_err(RecordingError::Io)?;
        if !metadata.is_dir() || metadata.permissions().mode() & 0o7777 != 0o700 {
            return Err(RecordingError::UnsafeDirectory);
        }
        let temporary = tempfile::Builder::new()
            .prefix(".recording-")
            .permissions(fs::Permissions::from_mode(0o600))
            .tempfile_in(parent)
            .map_err(RecordingError::Io)?;
        let (mut file, temporary_path) = temporary.into_parts();
        let mut writer = hound::WavWriter::new(
            BufWriter::new(&mut file),
            hound::WavSpec {
                channels: self.channels,
                sample_rate: self.sample_rate,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            },
        )
        .map_err(RecordingError::Wav)?;
        for &sample in &self.samples {
            writer.write_sample(sample).map_err(RecordingError::Wav)?;
        }
        writer.finalize().map_err(RecordingError::Wav)?;
        file.sync_all().map_err(RecordingError::Io)?;
        close_file(file).map_err(RecordingError::Io)?;
        temporary_path
            .persist(path)
            .map_err(|error| RecordingError::Io(error.error))?;
        Ok(())
    }
}

pub fn recording_path() -> Result<PathBuf, RecordingError> {
    let xdg = std::env::var_os("XDG_DATA_HOME");
    let home = std::env::var_os("HOME");
    resolve_recording_path(
        xdg.as_deref().map(Path::new),
        home.as_deref().map(Path::new),
    )
}

pub fn resolve_recording_path(
    xdg: Option<&Path>,
    home: Option<&Path>,
) -> Result<PathBuf, RecordingError> {
    let data = if let Some(absolute) = xdg.filter(|path| path.is_absolute()) {
        absolute.to_path_buf()
    } else {
        home.filter(|path| path.is_absolute())
            .ok_or(RecordingError::MissingHome)?
            .join(".local/share")
    };
    Ok(data.join("pitchee-desktop/recording.wav"))
}

fn close_file(file: File) -> io::Result<()> {
    let fd = file.into_raw_fd();
    // this descriptor is owned here and never used again. on linux, even a failed
    // close releases it, so retrying could close a descriptor reused by another thread
    if unsafe { libc::close(fd) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        error::Error,
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };

    fn directory() -> tempfile::TempDir {
        let root = if Path::new("/tmp/opencode").is_dir() {
            PathBuf::from("/tmp/opencode")
        } else {
            std::env::temp_dir()
        };
        tempfile::Builder::new()
            .prefix("pitchee-recording-test-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in(root)
            .unwrap()
    }

    fn recording() -> Recording {
        Recording {
            samples: vec![-1.0, -0.12345679, -0.0, 0.0, 0.12345679, 1.0],
            sample_rate: 48_000,
            channels: 2,
        }
    }

    #[test]
    fn rejects_invalid_data_without_replacing_existing_recording() {
        let dir = directory();
        let path = dir.path().join("recording.wav");
        let mut writer = hound::WavWriter::create(
            &path,
            hound::WavSpec {
                channels: 1,
                sample_rate: 8_000,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            },
        )
        .unwrap();
        writer.write_sample(0.25_f32).unwrap();
        writer.finalize().unwrap();
        let previous = fs::read(&path).unwrap();
        let invalid = [
            Recording {
                samples: vec![],
                ..recording()
            },
            Recording {
                samples: vec![0.0],
                ..recording()
            },
            Recording {
                channels: 0,
                ..recording()
            },
            Recording {
                sample_rate: 0,
                ..recording()
            },
            Recording {
                sample_rate: u32::MAX,
                ..recording()
            },
            Recording {
                channels: u16::MAX,
                samples: vec![0.0; u16::MAX as usize],
                ..recording()
            },
            Recording {
                samples: vec![f32::NAN, 0.0],
                ..recording()
            },
            Recording {
                samples: vec![f32::INFINITY, 0.0],
                ..recording()
            },
            Recording {
                samples: vec![f32::NEG_INFINITY, 0.0],
                ..recording()
            },
            Recording {
                samples: vec![1.0001, 0.0],
                ..recording()
            },
            Recording {
                samples: vec![-1.0001, 0.0],
                ..recording()
            },
        ];
        for invalid in invalid {
            assert!(invalid.validate().is_err(), "accepted {invalid:?}");
            assert!(invalid.save(&path).is_err());
            assert_eq!(fs::read(&path).unwrap(), previous);
        }
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn float32_roundtrip_preserves_native_format_frames_and_values() {
        let dir = directory();
        let path = dir.path().join("recording.wav");
        for (rate, channels) in [(44_100, 1), (48_000, 2)] {
            let input = Recording {
                sample_rate: rate,
                channels,
                ..recording()
            };
            input.save(&path).unwrap();
            let mut reader = hound::WavReader::open(&path).unwrap();
            assert_eq!(
                reader.spec(),
                hound::WavSpec {
                    sample_rate: rate,
                    channels,
                    bits_per_sample: 32,
                    sample_format: hound::SampleFormat::Float
                }
            );
            assert_eq!(reader.duration(), 6 / u32::from(channels));
            let actual: Vec<u32> = reader
                .samples::<f32>()
                .map(|n| n.unwrap().to_bits())
                .collect();
            assert_eq!(
                actual,
                input
                    .samples
                    .iter()
                    .map(|n| n.to_bits())
                    .collect::<Vec<_>>()
            );
        }
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn persistence_does_not_apply_the_capture_duration_limit() {
        let dir = directory();
        let path = dir.path().join("recording.wav");
        Recording {
            samples: vec![0.0; 121 * 8_000],
            sample_rate: 8_000,
            channels: 1,
        }
        .save(&path)
        .unwrap();
        assert_eq!(hound::WavReader::open(path).unwrap().duration(), 968_000);
    }

    #[test]
    fn xdg_resolution_is_absolute_and_does_not_require_home_with_override() {
        assert_eq!(
            resolve_recording_path(Some(Path::new("/data")), None).unwrap(),
            Path::new("/data/pitchee-desktop/recording.wav")
        );
        for xdg in [None, Some(Path::new("relative")), Some(Path::new(""))] {
            assert_eq!(
                resolve_recording_path(xdg, Some(Path::new("/home/example"))).unwrap(),
                Path::new("/home/example/.local/share/pitchee-desktop/recording.wav")
            );
        }
    }

    #[test]
    fn missing_or_unusable_home_is_recoverable() {
        for home in [None, Some(Path::new("")), Some(Path::new("relative"))] {
            assert!(resolve_recording_path(None, home).is_err());
            assert!(resolve_recording_path(Some(Path::new("relative")), home).is_err());
        }
    }

    #[test]
    fn creates_private_directory_and_audio_without_changing_ancestors() {
        let dir = directory();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
        let app = dir.path().join("data/pitchee-desktop");
        let path = app.join("recording.wav");
        recording().save(&path).unwrap();
        assert_eq!(
            fs::metadata(&app).unwrap().permissions().mode() & 0o7777,
            0o700
        );
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o7777,
            0o600
        );
        assert_eq!(
            fs::metadata(dir.path()).unwrap().permissions().mode() & 0o7777,
            0o755
        );
    }

    #[test]
    fn refuses_symlink_destination_directory() {
        let dir = directory();
        let target = dir.path().join("target");
        fs::create_dir(&target).unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).unwrap();
        let link = dir.path().join("pitchee-desktop");
        symlink(&target, &link).unwrap();
        assert!(recording().save(&link.join("recording.wav")).is_err());
        assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
    }

    #[test]
    fn refuses_existing_non_private_directory_without_chmod() {
        let dir = directory();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(recording().save(&dir.path().join("recording.wav")).is_err());
        assert_eq!(
            fs::metadata(dir.path()).unwrap().permissions().mode() & 0o777,
            0o755
        );
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn failed_rename_preserves_destination_and_cleans_scratch_file() {
        let dir = directory();
        let destination = dir.path().join("recording.wav");
        fs::write(&destination, b"retained").unwrap();
        // the trailing separator forces rename to fail even as root
        let mut failing_path = destination.as_os_str().to_os_string();
        failing_path.push("/");
        let error = recording().save(Path::new(&failing_path)).unwrap_err();
        assert!(error.source().is_some());
        assert!(error.to_string().starts_with(char::is_lowercase));
        assert_eq!(fs::read(&destination).unwrap(), b"retained");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn mkdir_failure_preserves_cause_and_existing_file() {
        let dir = directory();
        let parent = dir.path().join("blocked");
        fs::write(&parent, b"retained").unwrap();
        let error = recording()
            .save(&parent.join("app/recording.wav"))
            .unwrap_err();
        assert!(error.source().is_some());
        assert_eq!(fs::read(&parent).unwrap(), b"retained");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
