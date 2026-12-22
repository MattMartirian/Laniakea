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

/// Where a library goes when the user picks `chosen`: the folder itself if it
/// already holds a library or is empty, else a `Laniakea` folder inside it,
/// so the user's own files never mix with ours.
pub fn library_location(chosen: &Path) -> io::Result<PathBuf> {
    if !chosen.is_absolute() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "relative"));
    }
    if laniakea_core::Layout::exists(chosen) || is_empty_or_missing(chosen)? {
        return Ok(chosen.to_owned());
    }
    let inner = chosen.join("Laniakea");
    if laniakea_core::Layout::exists(&inner) || is_empty_or_missing(&inner)? {
        return Ok(inner);
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "occupied"))
}

fn is_empty_or_missing(dir: &Path) -> io::Result<bool> {
    match fs::read_dir(dir) {
        Ok(mut entries) => Ok(entries.next().is_none()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(err) => Err(err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_a_subfolder_when_the_choice_has_files() {
        let tmp = tempfile::tempdir().unwrap();
        let empty = tmp.path().join("empty");
        assert_eq!(library_location(&empty).unwrap(), empty);

        fs::write(tmp.path().join("photo.jpg"), b"x").unwrap();
        assert_eq!(library_location(tmp.path()).unwrap(), tmp.path().join("Laniakea"));
        assert!(library_location(Path::new("relative")).is_err());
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
        assert!(Config::load(&path).master_unlocks_single);
        Config { master_unlocks_single: false, ..Config::default() }.save(&path).unwrap();
        assert!(!Config::load(&path).master_unlocks_single);
    }
}
