//! Deleting: items and folders go to the app's own trash (GDD 5.6), never
//! straight to oblivion. A deleted file or folder is renamed into
//! `trash/<id>/` (same volume, so nothing is copied) and leaves the index.
//! Entries older than `TRASH_DAYS` are purged.

use std::fs;
use std::path::Path;

use rusqlite::{Connection, params};

use crate::error::{Error, Result};
use crate::ids::{self, PUBLIC_ROOT};
use crate::import::now_millis;
use crate::library::Library;

/// Days a deleted entry waits in the trash before it is purged for good.
pub const TRASH_DAYS: i64 = 30;
const DAY_MS: i64 = 86_400_000;

/// Ids of a folder and every folder under it, deepest last.
fn subtree(conn: &Connection, id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "WITH RECURSIVE sub(id) AS (
            SELECT ?1 UNION ALL SELECT f.id FROM folders f JOIN sub ON f.parent_id = sub.id)
         SELECT id FROM sub",
    )?;
    let ids = stmt.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(ids)
}

impl Library {
    /// Moves `path` (a file or a folder) into a new trash entry and records it.
    /// A path that is already gone records nothing and is not an error.
    fn to_trash(&self, conn: &Connection, path: &Path, kind: &str, folder_id: &str) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let entry = ids::new_id();
        let name = path.file_name().ok_or(Error::InvalidRequest)?.to_string_lossy().into_owned();
        let dir = self.layout.trash_dir(&entry);
        fs::create_dir_all(&dir)?;
        if let Err(err) = fs::rename(path, dir.join(&name)) {
            let _ = fs::remove_dir(&dir);
            return Err(err.into());
        }
        conn.execute(
            "INSERT INTO trash (id, kind, name, folder_id, deleted) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![entry, kind, name, folder_id, now_millis()],
        )?;
        Ok(())
    }

    fn forget_thumbnail(&self, item_id: &str) {
        let _ = fs::remove_file(self.layout.thumb_path(item_id));
    }

    /// Sends one item to the trash. Unknown ids are ignored (already gone).
    pub fn delete_item(&self, id: &str) -> Result<()> {
        if !ids::is_valid_id(id) || id == PUBLIC_ROOT {
            return Ok(());
        }
        let _files = self.files_lock();
        let conn = self.db();
        let path = match self.item_path(&conn, id) {
            Err(Error::NotFound) => return Ok(()),
            other => other?,
        };
        let folder: String = conn.query_row("SELECT folder_id FROM items WHERE id = ?1", [id], |r| r.get(0))?;
        self.to_trash(&conn, &path, "item", &folder)?;
        conn.execute("DELETE FROM items WHERE id = ?1", [id])?;
        self.forget_thumbnail(id);
        Ok(())
    }

    /// Sends a folder, with everything in it, to the trash. Returns how many
    /// items it held. Zone roots cannot be deleted.
    pub fn delete_folder(&self, id: &str) -> Result<u64> {
        if id == PUBLIC_ROOT {
            return Err(Error::InvalidRequest);
        }
        let _files = self.files_lock();
        let mut conn = self.db();
        Self::require_folder(&conn, id)?;
        let dir = self.folder_dir(&conn, id)?;
        let parent: String = conn.query_row("SELECT parent_id FROM folders WHERE id = ?1", [id], |r| r.get(0))?;
        let folders = subtree(&conn, id)?;
        let mut items = Vec::new();
        for folder in &folders {
            let mut stmt = conn.prepare("SELECT id FROM items WHERE folder_id = ?1")?;
            items.extend(stmt.query_map([folder], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?);
        }

        self.to_trash(&conn, &dir, "folder", &parent)?;
        let tx = conn.transaction()?;
        for item in &items {
            tx.execute("DELETE FROM items WHERE id = ?1", [item])?;
        }
        // Deepest folders first, so no row points at a deleted parent.
        for folder in folders.iter().rev() {
            tx.execute("DELETE FROM folders WHERE id = ?1", [folder])?;
        }
        tx.commit()?;
        for item in &items {
            self.forget_thumbnail(item);
        }
        Ok(items.len() as u64)
    }

    /// Removes trash entries older than `TRASH_DAYS`. Returns how many went.
    pub fn purge_trash(&self) -> Result<u64> {
        let _files = self.files_lock();
        let conn = self.db();
        let cutoff = now_millis() - TRASH_DAYS * DAY_MS;
        let old: Vec<String> = {
            let mut stmt = conn.prepare("SELECT id FROM trash WHERE deleted < ?1")?;
            stmt.query_map([cutoff], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
        };
        let mut purged = 0;
        for entry in old {
            let dir = self.layout.trash_dir(&entry);
            if dir.exists() && fs::remove_dir_all(&dir).is_err() {
                continue;
            }
            conn.execute("DELETE FROM trash WHERE id = ?1", [&entry])?;
            purged += 1;
        }
        Ok(purged)
    }
}
