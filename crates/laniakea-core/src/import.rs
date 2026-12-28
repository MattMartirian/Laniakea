//! Bringing files into the library and moving them between folders.
//!
//! Moves follow INV-D4: a moved file is copied, verified by hash and only
//! then is the original removed. A rename on the same volume is atomic, so it
//! needs no copy.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::params;

use crate::error::{Error, Result};
use crate::ids::{self, PUBLIC_ROOT};
use crate::library::Library;
use crate::media;
use crate::model::{ImportMode, ImportReport, ItemKind};

pub(crate) fn hash_file(path: &Path) -> Result<String> {
    let mut hasher = blake3::Hasher::new();
    let mut file = File::open(path)?;
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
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
fn keep_modified(from: &Path, copy: &Path) -> std::io::Result<()> {
    if cfg!(windows) {
        return Ok(());
    }
    fs::File::options().write(true).open(copy)?.set_modified(fs::metadata(from)?.modified()?)
}

/// Copies `from` to `to` through a temporary name in the same folder, so a
/// half-written file never looks like a real one.
fn copy_file(from: &Path, to: &Path) -> Result<()> {
    let name = to.file_name().ok_or(Error::InvalidName)?.to_string_lossy();
    let partial = to.with_file_name(format!(".{name}.part"));
    if let Err(err) = fs::copy(from, &partial).and_then(|_| keep_modified(from, &partial)) {
        let _ = fs::remove_file(&partial);
        return Err(err.into());
    }
    if let Err(err) = fs::rename(&partial, to) {
        let _ = fs::remove_file(&partial);
        return Err(err.into());
    }
    Ok(())
}

/// Moves a file: rename when possible, else copy, verify and delete.
/// Returns the hash of the file at its new place.
fn move_file(from: &Path, to: &Path) -> Result<String> {
    if fs::rename(from, to).is_ok() {
        return hash_file(to);
    }
    let original = hash_file(from)?;
    copy_file(from, to)?;
    let copied = hash_file(to)?;
    if copied != original {
        let _ = fs::remove_file(to);
        return Err(Error::VerifyFailed);
    }
    fs::remove_file(from)?;
    Ok(copied)
}

impl Library {
    /// Imports image files into a Public folder. Files that are not
    /// supported images are skipped and left untouched.
    pub fn import(&self, folder_id: &str, paths: &[impl AsRef<Path>], mode: ImportMode) -> Result<ImportReport> {
        let dir = {
            let conn = self.db();
            Self::require_folder(&conn, folder_id)?;
            self.folder_dir(&conn, folder_id)?
        };
        fs::create_dir_all(&dir)?;
        let mut report = ImportReport::default();
        for path in paths {
            match self.import_one(folder_id, &dir, path.as_ref(), mode) {
                Ok(()) => report.imported += 1,
                Err(Error::Unsupported | Error::InvalidName | Error::NotProcessable) => report.skipped += 1,
                Err(_) => report.failed += 1,
            }
        }
        Ok(report)
    }

    fn import_one(&self, folder_id: &str, dir: &Path, source: &Path, mode: ImportMode) -> Result<()> {
        let meta = fs::metadata(source)?;
        let head = if meta.is_file() && !media::has_image_extension(source) { media::read_head(source)? } else { Vec::new() };
        let audio = meta.is_file() && media::sniff_audio(source, &head).is_some();
        let video = meta.is_file() && !audio && media::has_video_extension(source) && media::sniff_video(&head).is_some();
        if !meta.is_file() || !(video || audio || media::has_image_extension(source)) {
            return Err(Error::Unsupported);
        }
        // Audio and video are not decoded here: the size is a placeholder until the player has seen the file.
        let (width, height) = if audio {
            media::AUDIO_PLACEHOLDER_SIZE
        } else if video {
            media::VIDEO_PLACEHOLDER_SIZE
        } else {
            self.decoder.probe(media::read_file(source)?)?
        };
        let kind = if audio {
            ItemKind::Audio
        } else if video {
            ItemKind::Video
        } else {
            ItemKind::Image
        };
        let wanted = source.file_name().ok_or(Error::InvalidName)?.to_string_lossy().into_owned();
        let wanted = crate::names::check_name(&wanted)?;

        // File changes are serialized; the database lock is not held while
        // copying, so browsing stays responsive during an import.
        let _files = self.files_lock();
        let file_name = {
            let conn = self.db();
            Self::free_file_name(&conn, folder_id, dir, &wanted)?
        };
        let dest = dir.join(&file_name);
        let hash = match mode {
            ImportMode::Copy => {
                copy_file(source, &dest)?;
                hash_file(&dest)?
            }
            ImportMode::Move => move_file(source, &dest)?,
        };

        let conn = self.db();
        let inserted = conn.execute(
            "INSERT INTO items (id, folder_id, file_name, title, kind, size, modified, added, width, height, hash)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                ids::new_id(),
                folder_id,
                file_name,
                title_of(&file_name),
                kind.as_str(),
                meta.len() as i64,
                millis(meta.modified()),
                now_millis(),
                width,
                height,
                hash,
            ],
        );
        // Still holding the database: no read can settle a view between the insert and this.
        self.unsettle();
        if let Err(err) = inserted {
            // Never lose the user's file: a moved original now lives at
            // `dest`, so only a plain copy is cleaned up.
            if mode == ImportMode::Copy {
                let _ = fs::remove_file(&dest);
            }
            return Err(err.into());
        }
        Ok(())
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
