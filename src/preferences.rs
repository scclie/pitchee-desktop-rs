use crate::advanced::{AdvancedSettings, AdvancedUpdate, host_processors};
use crate::design::palette::Palette;
use crate::passages::{PassageSettings, PassageSource, trim_passage};
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, IntoRawFd},
        unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

pub const CURRENT_ONBOARDING_VERSION: u64 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VoicePreference {
    Masculine,
    Feminine,
}

impl From<VoicePreference> for crate::core::ScoreProfile {
    fn from(preference: VoicePreference) -> Self {
        match preference {
            VoicePreference::Masculine => Self::Masculinization,
            VoicePreference::Feminine => Self::Feminization,
        }
    }
}

impl VoicePreference {
    pub const ALL: [Self; 2] = [Self::Masculine, Self::Feminine];

    pub fn from_raw(raw: Option<&str>) -> Option<Self> {
        match raw {
            Some("masculine") => Some(Self::Masculine),
            Some("feminine") => Some(Self::Feminine),
            _ => None,
        }
    }

    pub fn raw_value(self) -> &'static str {
        match self {
            Self::Masculine => "masculine",
            Self::Feminine => "feminine",
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Snapshot {
    pub voice_preference: Option<VoicePreference>,
    pub onboarding_completed_version: u64,
    pub theme_palette: Palette,
    pub passages: PassageSettings,
    pub advanced: AdvancedSettings,
}

impl Snapshot {
    pub fn has_completed_onboarding(&self) -> bool {
        self.onboarding_completed_version >= CURRENT_ONBOARDING_VERSION
    }

    pub fn effective_preference(&self) -> VoicePreference {
        self.voice_preference.unwrap_or(VoicePreference::Feminine)
    }
}

pub fn config_path(xdg: Option<&Path>, home: Option<&Path>) -> io::Result<PathBuf> {
    let base = match xdg.filter(|path| path.is_absolute()) {
        Some(path) => path.to_path_buf(),
        None => home
            .filter(|path| path.is_absolute())
            .ok_or_else(|| io::Error::other("home directory is unavailable"))?
            .join(".config"),
    };
    Ok(base.join("pitchee-desktop/voice_preferences.json"))
}

#[derive(Clone, Debug)]
pub struct ConfigStore {
    path: PathBuf,
    processors: usize,
    pending_directory_parents: Arc<Mutex<Vec<PathBuf>>>,
}

impl ConfigStore {
    pub fn advanced_thread_cap(&self) -> usize {
        self.processors.clamp(1, 8)
    }

    pub fn advanced_defaults(&self) -> AdvancedSettings {
        AdvancedSettings::defaults_for_processors(self.processors)
    }

    pub fn new(path: PathBuf) -> Self {
        Self::with_processors(path, host_processors())
    }

    /// fixes the processor policy for defaults and updates without host discovery
    pub fn with_processors(path: PathBuf, processors: usize) -> Self {
        Self {
            path,
            processors,
            pending_directory_parents: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn from_environment() -> io::Result<Self> {
        let xdg = std::env::var_os("XDG_CONFIG_HOME");
        let home = std::env::var_os("HOME");
        config_path(
            xdg.as_deref().map(Path::new),
            home.as_deref().map(Path::new),
        )
        .map(Self::new)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn directory(&self) -> io::Result<File> {
        let parent = self
            .path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .ok_or_else(|| io::Error::other("config directory is unavailable"))?;
        let directory = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(parent)?;
        let metadata = directory.metadata()?;
        if metadata.uid() != unsafe { libc::geteuid() } || metadata.mode() & 0o7777 != 0o700 {
            return Err(io::Error::other(
                "config directory must be private with mode 0700",
            ));
        }
        Ok(directory)
    }

    fn create_directories(&self, pending_parents: &mut Vec<PathBuf>) -> io::Result<()> {
        let application = self
            .path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .ok_or_else(|| io::Error::other("config directory is unavailable"))?;
        let mut missing = Vec::new();
        let mut current = application;
        loop {
            match fs::metadata(current) {
                Ok(metadata) if metadata.is_dir() => break,
                Ok(_) => return Err(io::Error::other("config ancestor must be a directory")),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    missing.push(current);
                    current = current
                        .parent()
                        .filter(|path| !path.as_os_str().is_empty())
                        .unwrap_or(Path::new("."));
                }
                Err(error) => return Err(error),
            }
        }
        for directory in missing.into_iter().rev() {
            match DirBuilder::new()
                .mode(if directory == application {
                    0o700
                } else {
                    0o777
                })
                .create(directory)
            {
                Ok(()) => {
                    let parent = directory
                        .parent()
                        .filter(|path| !path.as_os_str().is_empty())
                        .unwrap_or(Path::new("."));
                    pending_parents.push(parent.to_path_buf());
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    fn anchored_path(&self, directory: &File) -> io::Result<PathBuf> {
        let name = self
            .path
            .file_name()
            .ok_or_else(|| io::Error::other("config filename is unavailable"))?;
        // retain the opened directory across rename and never follow an application directory symlink
        Ok(PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd())).join(name))
    }

    pub fn load(&self) -> io::Result<Snapshot> {
        let directory = match self.directory() {
            Ok(directory) => directory,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return self.snapshot(&serde_json::json!({}));
            }
            Err(error) => return Err(error),
        };
        self.snapshot(&self.load_document(&self.anchored_path(&directory)?)?)
    }

    fn load_document(&self, path: &Path) -> io::Result<serde_json::Value> {
        let mut file = match OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(serde_json::json!({}));
            }
            Err(error) => return Err(error),
        };
        let metadata = file.metadata()?;
        if !metadata.is_file()
            || metadata.uid() != unsafe { libc::geteuid() }
            || metadata.mode() & 0o7777 != 0o600
            || metadata.nlink() != 1
        {
            return Err(io::Error::other(
                "config file must be a private regular file with mode 0600",
            ));
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        let value: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|_| io::Error::other("voice preferences contain invalid json"))?;
        self.snapshot(&value)?;
        Ok(value)
    }

    fn snapshot(&self, value: &serde_json::Value) -> io::Result<Snapshot> {
        let object = value
            .as_object()
            .ok_or_else(|| io::Error::other("voice preferences must be a json object"))?;
        let version = match object.get("onboarding_completed_version") {
            None => 0,
            Some(value) => value.as_u64().ok_or_else(|| {
                io::Error::other("onboarding version must be a nonnegative integer")
            })?,
        };
        let raw = match object.get("voice_preference") {
            None | Some(serde_json::Value::Null) => None,
            Some(value) => Some(
                value
                    .as_str()
                    .ok_or_else(|| io::Error::other("voice preference must be a string"))?,
            ),
        };
        let palette = match object.get("theme_palette") {
            None => None,
            Some(value) => Some(
                value
                    .as_str()
                    .ok_or_else(|| io::Error::other("theme palette must be a string"))?,
            ),
        };
        Ok(Snapshot {
            advanced: AdvancedSettings::from_document(value, self.processors)?,
            voice_preference: VoicePreference::from_raw(raw),
            onboarding_completed_version: version,
            theme_palette: Palette::from_storage_id(palette),
            passages: PassageSettings {
                source: PassageSource::from_raw(match object.get("passage_source") {
                    None => None,
                    Some(value) => Some(
                        value
                            .as_str()
                            .ok_or_else(|| io::Error::other("passage source must be a string"))?,
                    ),
                }),
                official_index: match object.get("passage_official_index") {
                    None => 0,
                    Some(value) => match (value.as_i64(), value.as_u64()) {
                        (Some(index), _) => index.clamp(0, 5) as usize,
                        (_, Some(index)) => index.min(5) as usize,
                        _ => return Err(io::Error::other("passage index must be an integer")),
                    },
                },
                custom_text: match object.get("passage_custom_text") {
                    None => String::new(),
                    Some(value) => value
                        .as_str()
                        .ok_or_else(|| io::Error::other("custom passage must be a string"))?
                        .to_owned(),
                },
            },
        })
    }

    pub fn complete(&self, preference: VoicePreference) -> io::Result<Snapshot> {
        self.complete_with_parent_sync(preference, |parent| {
            OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_DIRECTORY)
                .open(parent)?
                .sync_all()
        })
    }

    fn complete_with_parent_sync(
        &self,
        preference: VoicePreference,
        sync_parent: impl FnMut(&Path) -> io::Result<()>,
    ) -> io::Result<Snapshot> {
        self.write_preference(preference, true, sync_parent)
    }

    pub fn update_preference(&self, preference: VoicePreference) -> io::Result<Snapshot> {
        self.write_preference(preference, false, |parent| {
            OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_DIRECTORY)
                .open(parent)?
                .sync_all()
        })
    }

    pub fn update_palette(&self, palette: Palette) -> io::Result<Snapshot> {
        self.write_document(
            |document| document["theme_palette"] = palette.storage_id().into(),
            |parent| {
                OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_DIRECTORY)
                    .open(parent)?
                    .sync_all()
            },
        )
    }

    pub fn update_advanced(&self, update: AdvancedUpdate) -> io::Result<Snapshot> {
        let update = update.normalized(self.processors)?;
        self.write_document(
            |document| update.apply(document),
            |parent| {
                OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_DIRECTORY)
                    .open(parent)?
                    .sync_all()
            },
        )
    }

    pub fn update_passage_source(&self, source: PassageSource) -> io::Result<Snapshot> {
        self.write_passage_field("passage_source", source.raw_value().into())
    }

    pub fn update_passage_index(&self, index: usize) -> io::Result<Snapshot> {
        self.write_passage_field("passage_official_index", index.min(5).into())
    }

    pub fn update_passage_custom(&self, text: &str) -> io::Result<Snapshot> {
        self.write_passage_field("passage_custom_text", trim_passage(text).into())
    }

    fn write_passage_field(&self, key: &str, value: serde_json::Value) -> io::Result<Snapshot> {
        // android's separate passage_preferences keys share the private desktop document namespace
        self.write_document(
            |document| document[key] = value,
            |parent| {
                OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_DIRECTORY)
                    .open(parent)?
                    .sync_all()
            },
        )
    }

    fn write_preference(
        &self,
        preference: VoicePreference,
        complete: bool,
        sync_parent: impl FnMut(&Path) -> io::Result<()>,
    ) -> io::Result<Snapshot> {
        self.write_document(
            |document| {
                document["voice_preference"] = preference.raw_value().into();
                if complete {
                    document["onboarding_completed_version"] = CURRENT_ONBOARDING_VERSION.into();
                }
            },
            sync_parent,
        )
    }

    fn write_document(
        &self,
        update: impl FnOnce(&mut serde_json::Value),
        mut sync_parent: impl FnMut(&Path) -> io::Result<()>,
    ) -> io::Result<Snapshot> {
        // clones retain failed mkdir syncs and serialize their save sequences off the gui thread
        let mut pending_parents = self
            .pending_directory_parents
            .lock()
            .map_err(|_| io::Error::other("voice preference save lock is unavailable"))?;
        self.create_directories(&mut pending_parents)?;
        let directory = self.directory()?;
        let path = self.anchored_path(&directory)?;
        // retry must never replace a corrupt or unsafe existing preference file
        let mut document = self.load_document(&path)?;
        update(&mut document);
        // only entries created by this store need a parent sync and failures remain pending
        while let Some(parent) = pending_parents.last() {
            sync_parent(parent)?;
            pending_parents.pop();
        }
        let mut temporary = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
        let bytes = serde_json::to_vec_pretty(&document)?;
        temporary.write_all(&bytes)?;
        temporary.flush()?;
        temporary.as_file().sync_all()?;
        let (file, temporary_path) = temporary.into_parts();
        close_file(file)?;
        temporary_path.persist(&path).map_err(|error| error.error)?;
        directory.sync_all().map_err(|error| {
            io::Error::other(format!(
                "preferences replaced but directory sync failed: {error}"
            ))
        })?;
        self.snapshot(&document)
    }
}

fn close_file(file: File) -> io::Result<()> {
    let fd = file.into_raw_fd();
    // close consumes the descriptor even on failure and must not be retried
    if unsafe { libc::close(fd) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_update_retains_and_retries_failed_parent_syncs_across_clones() {
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(
            directory
                .path()
                .join("new/pitchee-desktop/voice_preferences.json"),
        );
        assert!(
            store
                .complete_with_parent_sync(VoicePreference::Feminine, |_| Err(io::Error::other(
                    "injected parent sync failure"
                )))
                .is_err()
        );
        assert!(!store.path().exists());
        let snapshot = store.clone().update_palette(Palette::Ocean).unwrap();
        assert_eq!(snapshot.theme_palette, Palette::Ocean);
        assert_eq!(snapshot.voice_preference, None);
        assert_eq!(snapshot.onboarding_completed_version, 0);
        assert!(store.pending_directory_parents.lock().unwrap().is_empty());
        assert_eq!(store.load().unwrap(), snapshot);
    }

    #[test]
    fn preference_update_retries_parent_syncs_shared_with_onboarding_clones() {
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(
            directory
                .path()
                .join("new/pitchee-desktop/voice_preferences.json"),
        );
        assert!(
            store
                .complete_with_parent_sync(VoicePreference::Feminine, |_| Err(io::Error::other(
                    "injected sync failure"
                )))
                .is_err()
        );
        assert!(!store.pending_directory_parents.lock().unwrap().is_empty());
        let clone = store.clone();
        let snapshot = clone.update_preference(VoicePreference::Masculine).unwrap();
        assert_eq!(snapshot.onboarding_completed_version, 0);
        assert!(store.pending_directory_parents.lock().unwrap().is_empty());
        assert_eq!(store.load().unwrap(), snapshot);
    }

    #[test]
    fn first_save_syncs_parent_entries_before_writing_and_propagates_sync_failure() {
        let directory = tempfile::tempdir().unwrap();
        let base = directory.path().join("new-config/nested");
        let store = ConfigStore::new(base.join("pitchee-desktop/voice_preferences.json"));
        let mut synced = Vec::new();
        let error = store
            .complete_with_parent_sync(VoicePreference::Masculine, |parent| {
                assert!(!store.path().exists());
                synced.push(parent.to_path_buf());
                if parent == directory.path().join("new-config") {
                    return Err(io::Error::other("injected parent sync failure"));
                }
                File::open(parent)?.sync_all()
            })
            .unwrap_err();
        assert_eq!(error.to_string(), "injected parent sync failure");
        assert_eq!(synced, [base.clone(), directory.path().join("new-config")]);
        assert!(!store.path().exists());
        assert_eq!(
            fs::read_dir(store.path().parent().unwrap())
                .unwrap()
                .count(),
            0
        );

        let before = br#"{"voice_preference":"feminine","onboarding_completed_version":2}"#;
        fs::write(store.path(), before).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(store.path(), fs::Permissions::from_mode(0o600)).unwrap();
        let clone = store.clone();
        let error = clone
            .complete_with_parent_sync(VoicePreference::Masculine, |_| {
                Err(io::Error::other("injected retry parent sync failure"))
            })
            .unwrap_err();
        assert_eq!(error.to_string(), "injected retry parent sync failure");
        assert_eq!(fs::read(store.path()).unwrap(), before);
        assert_eq!(
            fs::read_dir(store.path().parent().unwrap())
                .unwrap()
                .count(),
            1
        );

        let mut retry_synced = Vec::new();
        clone
            .complete_with_parent_sync(VoicePreference::Masculine, |parent| {
                assert_eq!(fs::read(store.path()).unwrap(), before);
                retry_synced.push(parent.to_path_buf());
                File::open(parent)?.sync_all()
            })
            .unwrap();
        assert_eq!(
            retry_synced,
            [
                directory.path().join("new-config"),
                directory.path().to_path_buf()
            ]
        );
        assert_eq!(
            store.load().unwrap().effective_preference(),
            VoicePreference::Masculine
        );

        store
            .complete_with_parent_sync(VoicePreference::Feminine, |_| {
                panic!("durably synced existing directory entries need no new parent sync")
            })
            .unwrap();
    }

    #[test]
    fn existing_execute_only_ancestor_is_never_opened_for_parent_sync() {
        use std::os::unix::fs::PermissionsExt;

        struct RestorePermissions(PathBuf, fs::Permissions);
        impl Drop for RestorePermissions {
            fn drop(&mut self) {
                fs::set_permissions(&self.0, self.1.clone()).unwrap();
            }
        }

        let directory = tempfile::tempdir().unwrap();
        let ancestor = directory.path().join("execute-only");
        let base = ancestor.join("user/config");
        fs::create_dir_all(&base).unwrap();
        let _restore = RestorePermissions(
            ancestor.clone(),
            fs::metadata(&ancestor).unwrap().permissions(),
        );
        fs::set_permissions(&ancestor, fs::Permissions::from_mode(0o111)).unwrap();
        if unsafe { libc::geteuid() } != 0 {
            assert_eq!(
                File::open(&ancestor).unwrap_err().kind(),
                io::ErrorKind::PermissionDenied
            );
        }
        let store = ConfigStore::new(base.join("pitchee-desktop/voice_preferences.json"));
        let mut synced = Vec::new();
        store
            .complete_with_parent_sync(VoicePreference::Masculine, |parent| {
                synced.push(parent.to_path_buf());
                assert_eq!(
                    parent, base,
                    "unrelated existing ancestors must never be opened for sync"
                );
                File::open(parent)?.sync_all()
            })
            .unwrap();
        assert_eq!(synced.as_slice(), std::slice::from_ref(&base));
        let restarted = ConfigStore::new(store.path().to_path_buf());
        restarted
            .complete_with_parent_sync(VoicePreference::Feminine, |_| {
                panic!("an existing private app directory needs no parent entry sync")
            })
            .unwrap();
        assert_eq!(
            restarted.load().unwrap().effective_preference(),
            VoicePreference::Feminine
        );
        restarted.complete(VoicePreference::Masculine).unwrap();
        assert_eq!(
            restarted.load().unwrap().effective_preference(),
            VoicePreference::Masculine
        );
    }
}
