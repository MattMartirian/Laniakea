//! Bringing files into the library and moving them between folders.
//!
//! What comes from outside goes through `transfer.rs`. A move between folders of
//! Public is a rename, which is atomic, so it needs no copy.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::params;

use crate::error::{Error, Result};
use crate::ids::{self, PUBLIC_ROOT};
use crate::library::Library;
use crate::model::{ImportMode, ImportReport};
use crate::sealer::NoSealer;
use crate::transfer::copy_durably;
use crate::watch::Check;

pub(crate) fn hash_file(path: &Path) -> Result<String> {
    hash_asking(path, &|_| Ok(()))
}

/// Like [`hash_file`], for one that may be big enough to be stopped halfway.
pub(crate) fn hash_asking(path: &Path, check: Check) -> Result<String> {
    let mut hasher = blake3::Hasher::new();
    let mut file = File::open(path)?;
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        check(n as u64)?;
    }
    Ok(hasher.finalize().to_hex().to_string())
}

pub(crate) fn millis(time: io::Result<SystemTime>) -> i64 {
    time.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64)
}

pub(crate) fn now_millis() -> i64 {
    millis(Ok(SystemTime::now()))
}

/// Title shown for a file: its name without the extension.
pub(crate) fn title_of(file_name: &str) -> String {
    match file_name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem.to_owned(),
        _ => file_name.to_owned(),
    }
}

/// Gives the copy the date of its original. Windows does it on its own when it copies; other systems do not.
pub(crate) fn keep_modified(from: &Path, copy: &Path) -> std::io::Result<()> {
    if cfg!(windows) {
        return Ok(());
    }
    fs::File::options().write(true).open(copy)?.set_modified(fs::metadata(from)?.modified()?)
}

/// Moves a file: rename when possible, else copy, verify and delete.
/// Returns the hash of the file at its new place.
pub(crate) fn move_file(from: &Path, to: &Path) -> Result<String> {
    if fs::rename(from, to).is_ok() {
        return hash_file(to);
    }
    // A half-written file never has the name of a real one.
    let name = to.file_name().ok_or(Error::InvalidName)?.to_string_lossy();
    let partial = to.with_file_name(format!(".{name}.part"));
    let original = hash_file(from)?;
    if let Err(err) = copy_durably(from, &partial, &|_| Ok(())).and_then(|()| Ok(fs::rename(&partial, to)?)) {
        let _ = fs::remove_file(&partial);
        return Err(err);
    }
    if hash_file(to)? != original {
        let _ = fs::remove_file(to);
        return Err(Error::VerifyFailed);
    }
    fs::remove_file(from)?;
    Ok(original)
}

impl Library {
    /// Imports files of any kind into a Public folder. What cannot be taken is
    /// skipped and left untouched. Folders go through [`Library::import_plan`].
    pub fn import(&self, folder_id: &str, paths: &[impl AsRef<Path>], mode: ImportMode) -> Result<ImportReport> {
        self.import_files(folder_id, paths, mode, &NoSealer)
    }

    /// Moves items to another Public folder, keeping their tags. Returns how
    /// many were moved.
    pub fn move_items(&self, item_ids: &[String], folder_id: &str) -> Result<u64> {
        let _files = self.files_lock();
        let conn = self.db();
        Self::require_folder(&conn, folder_id)?;
        let dir = self.folder_dir(&conn, folder_id)?;
        fs::create_dir_all(&dir)?;
        self.unsettle();
        let mut moved = 0;
        for id in item_ids {
            if !ids::is_valid_id(id) || id == PUBLIC_ROOT {
                continue;
            }
            let Ok(from) = self.item_path(&conn, id) else { continue };
            if from.parent() == Some(dir.as_path()) {
                continue;
            }
            let wanted = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let file_name = Self::free_file_name(&conn, folder_id, &dir, &wanted)?;
            let to = dir.join(&file_name);
            // Both ends are inside the library, usually one volume: a rename.
            if fs::rename(&from, &to).is_err() {
                continue;
            }
            let updated = conn
                .execute("UPDATE items SET folder_id = ?1, file_name = ?2, position = NULL WHERE id = ?3", params![folder_id, file_name, id])
                // A moved item starts over in every view that placed it.
                .and_then(|n| conn.execute("DELETE FROM view_order WHERE item_id = ?1", [id]).map(|_| n));
            if updated.is_err() {
                let _ = fs::rename(&to, &from);
                continue;
            }
            moved += 1;
        }
        Ok(moved)
    }
}
