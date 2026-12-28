//! Deleting: items and folders go to the app's own trash (GDD 5.6), never
//! straight to oblivion. A deleted file or folder is renamed into
//! `trash/<id>/` (same volume, so nothing is copied) and leaves the index.
//! Entries older than `TRASH_DAYS` are purged.

use std::fs;
use std::path::Path;

use rusqlite::{Connection, params};
use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::ids::{self, PUBLIC_ROOT};
use crate::import::now_millis;
use crate::library::Library;
use crate::model::{VaultId, ZoneKind};
use crate::zonetrash::{entries_before, item_note};

/// Days a deleted entry waits in the trash before it is purged for good.
pub const TRASH_DAYS: i64 = 30;
const DAY_MS: i64 = 86_400_000;

/// Ids of a folder and every folder under it, deepest last.
pub(crate) fn subtree(conn: &Connection, id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "WITH RECURSIVE sub(id) AS (
            SELECT ?1 UNION ALL SELECT f.id FROM folders f JOIN sub ON f.parent_id = sub.id)
         SELECT id FROM sub",
    )?;
    let ids = stmt.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(ids)
}

impl Library {
    /// Moves `path` (a file or a folder) into a new trash entry and records it, with the note that a restore
    /// needs. A path that is already gone records nothing and is not an error. Returns the new entry.
    fn to_trash(&self, conn: &Connection, path: &Path, kind: &str, folder_id: &str, note: &Value) -> Result<Option<String>> {
        if !path.exists() {
            return Ok(None);
        }
        let entry = ids::new_id();
        let name = path.file_name().ok_or(Error::InvalidRequest)?.to_string_lossy().into_owned();
        let dir = self.layout.trash_dir(&entry);
        fs::create_dir_all(&dir)?;
        if let Err(err) = fs::rename(path, dir.join(&name)) {
            let _ = fs::remove_dir(&dir);
            return Err(err.into());
        }
        Self::write_entry(conn, &entry, kind, &name, folder_id, note)?;
        Ok(Some(entry))
    }

    fn write_entry(conn: &Connection, entry: &str, kind: &str, name: &str, folder_id: &str, note: &Value) -> Result<()> {
        conn.execute(
            "INSERT INTO trash (id, kind, name, folder_id, deleted, payload) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![entry, kind, name, folder_id, now_millis(), note.to_string()],
        )?;
        Ok(())
    }

    fn forget_thumbnail(&self, item_id: &str) {
        for path in self.layout.thumb_leftovers(item_id) {
            let _ = fs::remove_file(path);
        }
    }

    /// Sends one item to the trash. Unknown ids are ignored (already gone).
    pub fn delete_item(&self, id: &str) -> Result<()> {
        self.delete_item_entry(id).map(|_| ())
    }

    /// [`Library::delete_item`], returning the trash entry it made.
    pub(crate) fn delete_item_entry(&self, id: &str) -> Result<Option<String>> {
        if !ids::is_valid_id(id) || id == PUBLIC_ROOT {
            return Ok(None);
        }
        let _files = self.files_lock();
        let conn = self.db();
        let path = match self.item_path(&conn, id) {
            Err(Error::NotFound) => return Ok(None),
            other => other?,
        };
        let (mut note, _, folder) = item_note(&conn, id)?;
        note["path"] = json!(Self::folder_names(&conn, &folder)?.join("/"));
        let entry = self.to_trash(&conn, &path, "item", &folder, &note)?;
        conn.execute("DELETE FROM items WHERE id = ?1", [id])?;
        self.forget_thumbnail(id);
        Ok(entry)
    }

    /// Sends a folder, with everything in it, to the trash. Returns how many
    /// items it held. Zone roots cannot be deleted.
    pub fn delete_folder(&self, id: &str) -> Result<u64> {
        self.delete_folder_entry(id).map(|(count, _)| count)
    }

    /// [`Library::delete_folder`], also returning the trash entry of the folder (if it had a directory).
    pub(crate) fn delete_folder_entry(&self, id: &str) -> Result<(u64, Option<String>)> {
        if id == PUBLIC_ROOT {
            return Err(Error::InvalidRequest);
        }
        let _files = self.files_lock();
        let mut conn = self.db();
        Self::require_folder(&conn, id)?;
        let dir = self.folder_dir(&conn, id)?;
        let parent: String = conn.query_row("SELECT parent_id FROM folders WHERE id = ?1", [id], |r| r.get(0))?;
        let folders = subtree(&conn, id)?;
        let mut vaults = Vec::new();
        let mut items = Vec::new();
        for folder in &folders {
            let mut stmt = conn.prepare("SELECT id FROM items WHERE folder_id = ?1")?;
            items.extend(stmt.query_map([folder], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?);
        }

        let mut path = Self::folder_names(&conn, &parent)?;
        path.push(Self::folder_names(&conn, id)?.pop().unwrap_or_default());
        let mut folder_notes = Vec::new();
        for folder in &folders {
            let (parent_id, name, vault): (Option<String>, String, i64) =
                conn.query_row("SELECT parent_id, name, vault FROM folders WHERE id = ?1", [folder], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            folder_notes.push(json!({"id": folder, "parent": parent_id, "name": name, "vault": vault}));
            vaults.extend(VaultId::parse(folder).filter(|_| vault > 0));
        }
        let mut item_notes = Vec::new();
        for item in &items {
            let (mut note, _, folder) = item_note(&conn, item)?;
            note["path"] = json!(Self::folder_names(&conn, &folder)?.join("/"));
            item_notes.push(note);
        }
        let note = json!({ "root": id, "path": path.join("/"), "folders": folder_notes, "items": item_notes });
        // One with a password of its own has no directory in Public, so there is only its row to keep.
        let locked = vaults.iter().any(|own| own.to_string() == id);
        let entry = if locked {
            let entry = ids::new_id();
            Self::write_entry(&conn, &entry, "folder", &path.pop().unwrap_or_default(), &parent, &note)?;
            Some(entry)
        } else {
            self.to_trash(&conn, &dir, "folder", &parent, &note)?
        };
        let tx = conn.transaction()?;
        for item in &items {
            tx.execute("DELETE FROM items WHERE id = ?1", [item])?;
        }
        // Deepest folders first, so no row points at a deleted parent.
        for folder in folders.iter().rev() {
            tx.execute("DELETE FROM folders WHERE id = ?1", [folder])?;
        }
        tx.commit()?;
        drop(conn);
        for item in &items {
            self.forget_thumbnail(item);
        }
        // In the trash they stay locked.
        vaults.into_iter().for_each(|vault| self.close_zone(ZoneKind::Vault(vault)));
        Ok((items.len() as u64, entry))
    }

    /// Removes trash entries older than `TRASH_DAYS`. Returns how many went.
    pub fn purge_trash(&self) -> Result<u64> {
        let _files = self.files_lock();
        let conn = self.db();
        let cutoff = now_millis() - TRASH_DAYS * DAY_MS;
        let old = entries_before(&conn, cutoff)?;
        let mut purged = 0;
        for (entry, vaults) in old {
            let dir = self.layout.trash_dir(&entry);
            if (dir.exists() && fs::remove_dir_all(&dir).is_err()) || self.destroy_vaults(&vaults).is_err() {
                continue;
            }
            let _ = fs::remove_file(self.layout.trash_thumb(&entry));
            conn.execute("DELETE FROM trash WHERE id = ?1", [&entry])?;
            purged += 1;
        }
        Ok(purged)
    }
}
