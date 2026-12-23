//! The service's own settings file: today, only where the library lives.
//! It sits in the per-user config folder, outside the library.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Library folder chosen by the user. `None` until the first run is done.
    pub library: Option<PathBuf>,
    /// Whether the master password may also open a single zone from its own unlock prompt. "Unlock all"
    /// always takes the master password. On by default.
    #[serde(default = "yes")]
    pub master_unlocks_single: bool,
}

fn yes() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Config { library: None, master_unlocks_single: true }
    }
}

impl Config {
    pub fn load(path: &Path) -> Config {
        // A missing or unreadable file means "first run": ask again rather
        // than guess a location.
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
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

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(Config::load(&path).master_unlocks_single);
        Config { master_unlocks_single: false, ..Config::default() }.save(&path).unwrap();
        assert!(!Config::load(&path).master_unlocks_single);
    }
}
