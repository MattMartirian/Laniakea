//! The service's own settings file: today, only where the library lives.
//! It sits in the per-user config folder, outside the library.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use laniakea_core::ZoneKind;
use serde::{Deserialize, Serialize};

/// Per zone: whether what is deleted there skips the trash and is gone for good. Off everywhere by default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermanentDelete {
    #[serde(default)]
    pub public: bool,
    #[serde(default)]
    pub private: bool,
    #[serde(default)]
    pub hidden: bool,
}

impl PermanentDelete {
    pub fn of(&self, zone: ZoneKind) -> bool {
        match zone {
            ZoneKind::Public => self.public,
            ZoneKind::Private => self.private,
            ZoneKind::Hidden => self.hidden,
            // Decided by the zone it is in.
            ZoneKind::Vault(_) => false,
        }
    }

    pub fn set(&mut self, zone: ZoneKind, on: bool) {
        match zone {
            ZoneKind::Public => self.public = on,
            ZoneKind::Private => self.private = on,
            ZoneKind::Hidden => self.hidden = on,
            ZoneKind::Vault(_) => {}
        }
    }
}

/// What happens when a zone opens and a tag it has was renamed elsewhere while it was locked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TagSync {
    /// The zone follows the rename by itself.
    #[default]
    Auto,
    /// The user is asked, once per rename, to join the tags or keep them apart.
    Ask,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Library folder chosen by the user. `None` until the first run is done.
    pub library: Option<PathBuf>,
    /// Whether the master password may also open a single zone from its own unlock prompt. "Unlock all"
    /// always takes the master password. On by default.
    #[serde(default = "yes")]
    pub master_unlocks_single: bool,
    /// Whether the protected zones lock when the computer sleeps.
    #[serde(default = "yes")]
    pub lock_on_sleep: bool,
    /// Whether they lock when its screen does.
    #[serde(default = "yes")]
    pub lock_on_screen_lock: bool,
    /// Which zones delete for good instead of using the trash.
    #[serde(default)]
    pub permanent_delete: PermanentDelete,
    /// How a renamed tag reaches a zone that was locked at the time.
    #[serde(default)]
    pub tag_sync: TagSync,
}

fn yes() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Config {
            library: None,
            master_unlocks_single: true,
            lock_on_sleep: true,
            lock_on_screen_lock: true,
            permanent_delete: PermanentDelete::default(),
            tag_sync: TagSync::default(),
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Config {
        // A missing or unreadable file means "first run": ask again rather
        // than guess a location.
        fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    /// Writes through a temporary file so a crash never leaves half a config.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let partial = path.with_extension("json.part");
        fs::write(&partial, serde_json::to_vec_pretty(self).expect("plain struct"))?;
        fs::rename(&partial, path)
    }
}

/// Where an existing library is when the user picks `chosen`: the folder itself, or a `Laniakea` folder
/// inside it. Only libraries that exist are found: a new one is made by the first-run wizard.
pub fn library_location(chosen: &Path) -> io::Result<PathBuf> {
    if !chosen.is_absolute() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "relative"));
    }
    for candidate in [chosen.to_owned(), chosen.join("Library"), chosen.join("Laniakea")] {
        if laniakea_core::Layout::exists(&candidate) {
            return Ok(candidate);
        }
    }
    Err(io::Error::new(io::ErrorKind::NotFound, "no library"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_an_existing_library_in_the_folder_or_its_laniakea_subfolder() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(library_location(tmp.path()).is_err(), "an empty folder is not a library");
        assert!(library_location(Path::new("relative")).is_err());
        drop(laniakea_core::Library::open(&tmp.path().join("Laniakea")).unwrap());
        assert_eq!(library_location(tmp.path()).unwrap(), tmp.path().join("Laniakea"));
        drop(laniakea_core::Library::open(&tmp.path().join("Library")).unwrap());
        assert_eq!(library_location(tmp.path()).unwrap(), tmp.path().join("Library"), "the default folder name is found too");
    }

    #[test]
    fn round_trips() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.json");
        assert!(Config::load(&path).library.is_none());
        Config { library: Some(tmp.path().to_owned()), ..Config::default() }.save(&path).unwrap();
        assert_eq!(Config::load(&path).library.as_deref(), Some(tmp.path()));
    }

    #[test]
    fn the_master_may_open_single_zones_unless_the_file_says_otherwise() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.json");
        assert!(Config::load(&path).master_unlocks_single);
        // A config written before the setting existed keeps the default.
        fs::write(&path, br#"{"library":null}"#).unwrap();
        let old = Config::load(&path);
        assert!(old.master_unlocks_single && old.lock_on_sleep && old.lock_on_screen_lock);
        Config { master_unlocks_single: false, ..Config::default() }.save(&path).unwrap();
        assert!(!Config::load(&path).master_unlocks_single);
    }
}
