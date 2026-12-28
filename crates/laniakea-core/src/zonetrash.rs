//! Deleting inside a protected zone (docs/protected-zones.md, step 9).
//!
//! The zone has its own trash, inside its encrypted index and its own folder: a deleted item's sealed file
//! and thumbnail move to `trash/<entry>/`, and everything needed to bring it back (its row, its wrapped file
//! key, its tags) is kept as a JSON note in the index's `trash` table, so it is encrypted with the zone. After
//! `TRASH_DAYS` the entry is purged for good. Nothing here ever touches Public's trash (INV-S5).

use std::fs;

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::ids;
use crate::import::now_millis;
use crate::library::Library;
use crate::model::{VaultId, ZoneKind};
use crate::names::check_name;
use crate::trash::TRASH_DAYS;

const DAY_MS: i64 = 86_400_000;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Everything about an item row that a restore needs.
pub(crate) fn item_note(conn: &Connection, id: &str) -> Result<(Value, String, String)> {
    let note = conn.query_row(
        "SELECT folder_id, file_name, title, kind, size, modified, added, width, height, hash, wrapped_key, duration FROM items WHERE id = ?1",
        [id],
        |r| {
            let key: Option<Vec<u8>> = r.get(10)?;
            Ok((
                json!({
                    "id": id, "folder": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "title": r.get::<_, String>(2)?,
                    "kind": r.get::<_, String>(3)?, "size": r.get::<_, i64>(4)?, "modified": r.get::<_, i64>(5)?,
                    "added": r.get::<_, i64>(6)?, "width": r.get::<_, i64>(7)?, "height": r.get::<_, i64>(8)?,
                    "hash": r.get::<_, String>(9)?, "key": key.map(|k| hex(&k)), "duration": r.get::<_, Option<i64>>(11)?,
                }),
                r.get::<_, String>(1)?,
                r.get::<_, String>(0)?,
            ))
        },
    )?;
    let mut stmt = conn.prepare("SELECT t.name FROM item_tags it JOIN tags t ON t.id = it.tag_id WHERE it.item_id = ?1 ORDER BY it.added, t.id")?;
    let tags: Vec<String> = stmt.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let mut value = note.0;
    value["tags"] = json!(tags);
    // A video's marks travel with it, so restoring it from the trash does not lose them.
    value["marks"] = json!(crate::marks::list(conn, id)?.into_iter().map(|m| json!({"at": m.at_ms, "name": m.name})).collect::<Vec<_>>());
    // So does the choice to follow it, and where it was left.
    value["resume"] = json!(crate::resume::get(conn, id)?);
    // And its equalizer.
    value["eq"] = json!(crate::eq::get(conn, id)?);
    Ok((value, note.1, note.2))
}

/// The folders with a password of their own that an entry of the trash holds.
pub(crate) fn vaults_in(note: &Value) -> Vec<VaultId> {
    let folders = note.get("folders").and_then(Value::as_array).into_iter().flatten();
    let own = folders.filter(|folder| folder.get("vault").and_then(Value::as_i64).unwrap_or(0) > 0);
    own.filter_map(|folder| folder.get("id").and_then(Value::as_str).and_then(VaultId::parse)).collect()
}

/// The entries deleted before a moment, each with what [`vaults_in`] finds in it.
pub(crate) fn entries_before(conn: &Connection, cutoff: i64) -> Result<Vec<(String, Vec<VaultId>)>> {
    let mut stmt = conn.prepare("SELECT id, payload FROM trash WHERE deleted < ?1")?;
    let rows = stmt.query_map([cutoff], |r| {
        let note = r.get::<_, Option<String>>(1)?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Value::Null);
        Ok((r.get(0)?, vaults_in(&note)))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

impl Library {
    /// Sends one item of an open zone to that zone's trash. An unknown id is ignored.
    pub fn delete_zone_item(&self, kind: ZoneKind, id: &str) -> Result<()> {
        self.delete_zone_item_entry(kind, id).map(|_| ())
    }

    /// [`Library::delete_zone_item`], returning the trash entry it made.
    pub(crate) fn delete_zone_item_entry(&self, kind: ZoneKind, id: &str) -> Result<Option<String>> {
        if !ids::is_valid_id(id) {
            return Ok(None);
        }
        let dir = self.zone_dir_name(kind)?;
        let _files = self.files_lock();
        let entry = self.with_zone(kind, |conn| Self::trash_item(&self.layout, conn, &dir, id, None))?;
        self.unsettle();
        Ok(entry)
    }

    /// Moves one item to the zone's trash and returns the new entry, or `None` when the item is not there.
    /// `parent_entry` is the folder entry that took it along.
    fn trash_item(layout: &crate::layout::Layout, conn: &Connection, dir: &str, id: &str, parent_entry: Option<&str>) -> Result<Option<String>> {
        let (mut note, name, folder) = match item_note(conn, id) {
            Ok(found) => found,
            Err(Error::NotFound) => return Ok(None),
            Err(other) => return Err(other),
        };
        note["path"] = json!(Self::folder_names(conn, &folder)?.join("/"));
        let entry = ids::new_id();
        let waiting = layout.zone_trash(dir, &entry);
        fs::create_dir_all(&waiting)?;
        let data = layout.zone_data(dir, id);
        if data.exists() {
            fs::rename(&data, waiting.join("data")).inspect_err(|_| {
                let _ = fs::remove_dir(&waiting);
            })?;
        }
        let thumb = layout.zone_thumb(dir, id);
        if thumb.exists() {
            let _ = fs::rename(&thumb, waiting.join("thumb"));
        }
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO trash (id, kind, name, folder_id, deleted, payload, parent_entry) VALUES (?1, 'item', ?2, ?3, ?4, ?5, ?6)",
            params![entry, name, folder, now_millis(), note.to_string(), parent_entry],
        )?;
        tx.execute("DELETE FROM items WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(Some(entry))
    }

    /// Sends a folder of an open zone, with everything in it, to the zone's trash. Returns how many items it
    /// held. A zone root cannot be deleted.
    pub fn delete_zone_folder(&self, kind: ZoneKind, id: &str) -> Result<u64> {
        self.delete_zone_folder_entry(kind, id).map(|(count, _)| count)
    }

    /// [`Library::delete_zone_folder`], also returning the trash entry of the folder.
    pub(crate) fn delete_zone_folder_entry(&self, kind: ZoneKind, id: &str) -> Result<(u64, String)> {
        if ids::is_zone_root(id) {
            return Err(Error::InvalidRequest);
        }
        let dir = self.zone_dir_name(kind)?;
        let _files = self.files_lock();
        let folder_entry = ids::new_id();
        let vaults = self.vaults_under(kind, id);
        let count = self.with_zone(kind, |conn| {
            Self::require_folder(conn, id)?;
            let mut stmt = conn.prepare(
                "WITH RECURSIVE sub(id) AS (SELECT ?1 UNION ALL SELECT f.id FROM folders f JOIN sub ON f.parent_id = sub.id)
                 SELECT f.id, f.parent_id, f.name, f.vault FROM folders f JOIN sub ON sub.id = f.id",
            )?;
            let folders: Vec<(String, Option<String>, String, i64)> =
                stmt.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?;
            let mut items: Vec<String> = Vec::new();
            for (folder, ..) in &folders {
                let mut stmt = conn.prepare("SELECT id FROM items WHERE folder_id = ?1")?;
                items.extend(stmt.query_map([folder], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?);
            }
            for item in &items {
                Self::trash_item(&self.layout, conn, &dir, item, Some(&folder_entry))?;
            }
            let parent: String = conn.query_row("SELECT parent_id FROM folders WHERE id = ?1", [id], |r| r.get(0))?;
            let name: String = conn.query_row("SELECT name FROM folders WHERE id = ?1", [id], |r| r.get(0))?;
            let mut path = Self::folder_names(conn, &parent)?;
            path.push(name.clone());
            let note = json!({
                "root": id, "path": path.join("/"),
                "folders": folders.iter().map(|(i, p, n, v)| json!({"id": i, "parent": p, "name": n, "vault": v})).collect::<Vec<_>>(),
            });
            let tx = conn.unchecked_transaction()?;
            tx.execute(
                "INSERT INTO trash (id, kind, name, folder_id, deleted, payload) VALUES (?1, 'folder', ?2, ?3, ?4, ?5)",
                params![folder_entry, name, parent, now_millis(), note.to_string()],
            )?;
            // Deepest first, so no row points at a deleted parent.
            for (folder, ..) in folders.iter().rev() {
                tx.execute("DELETE FROM folders WHERE id = ?1", [folder])?;
            }
            tx.commit()?;
            Ok(items.len() as u64)
        })?;
        // In the trash they stay locked.
        vaults.into_iter().for_each(|vault| self.close_zone(ZoneKind::Vault(vault)));
        self.unsettle();
        Ok((count, folder_entry))
    }

    /// Renames a folder of an open zone. It only changes the index: the zone has no directory to rename.
    pub fn rename_zone_folder(&self, kind: ZoneKind, id: &str, name: &str) -> Result<()> {
        if let ZoneKind::Vault(own) = self.zone_of_folder(id)
            && own.to_string() == id
        {
            return self.rename_vault(own, name);
        }
        let name = check_name(name)?;
        if ids::is_zone_root(id) {
            return Err(Error::InvalidRequest);
        }
        self.with_zone(kind, |conn| {
            Self::require_folder(conn, id)?;
            let parent: String = conn.query_row("SELECT parent_id FROM folders WHERE id = ?1", [id], |r| r.get(0))?;
            let taken: Option<i32> = conn
                .query_row("SELECT 1 FROM folders WHERE parent_id = ?1 AND name = ?2 COLLATE NOCASE AND id != ?3", params![parent, name, id], |r| r.get(0))
                .optional()?;
            if taken.is_some() {
                return Err(Error::NameTaken);
            }
            conn.execute("UPDATE folders SET name = ?1 WHERE id = ?2", params![name, id])?;
            Ok(())
        })
    }

    /// Sets the title shown for an item of an open zone, like [`Library::set_item_title`].
    pub fn set_zone_item_title(&self, kind: ZoneKind, id: &str, title: &str) -> Result<String> {
        let title = self.with_zone(kind, |conn| Self::set_title_in(conn, id, title))?;
        self.settle_file_vaults();
        Ok(title)
    }

    /// Removes the entries of a zone's trash older than `TRASH_DAYS`, sealed files included.
    pub fn purge_zone_trash(&self, kind: ZoneKind) -> Result<u64> {
        let dir = self.zone_dir_name(kind)?;
        let _files = self.files_lock();
        self.with_zone(kind, |conn| {
            let cutoff = now_millis() - TRASH_DAYS * DAY_MS;
            let old = entries_before(conn, cutoff)?;
            let mut purged = 0;
            for (entry, vaults) in old {
                let waiting = self.layout.zone_trash(&dir, &entry);
                if (waiting.exists() && fs::remove_dir_all(&waiting).is_err()) || self.destroy_vaults(&vaults).is_err() {
                    continue;
                }
                conn.execute("DELETE FROM trash WHERE id = ?1", [&entry])?;
                purged += 1;
            }
            Ok(purged)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::root_of;
    use crate::layout::Layout;
    use crate::model::ImportMode;
    use crate::sealer::testing::FakeSealer;
    use crate::zones::ZoneRegistry;
    use std::sync::Mutex;

    fn png() -> Vec<u8> {
        let mut bytes = Vec::new();
        image::DynamicImage::new_rgb8(4, 3).write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
        bytes
    }

    fn setup() -> (tempfile::TempDir, Library, String, FakeSealer) {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open_with(dir.path(), Box::new(crate::InProcessDecoder)).unwrap();
        let layout = Layout::new(dir.path());
        ZoneRegistry::load(&layout).unwrap().add(&layout, ZoneKind::Private).unwrap();
        library.open_zone(ZoneKind::Private, &[1; 32]).unwrap();
        let sealer = FakeSealer(Mutex::new(0));
        let folder = library.create_zone_folder(ZoneKind::Private, root_of(ZoneKind::Private), "album").unwrap();
        let sub = library.create_zone_folder(ZoneKind::Private, &folder, "inner").unwrap();
        let src = dir.path().join("p.png");
        std::fs::write(&src, png()).unwrap();
        library.import_to_zone(ZoneKind::Private, &folder, &[&src], ImportMode::Copy, &sealer).unwrap();
        library.import_to_zone(ZoneKind::Private, &sub, &[&src], ImportMode::Copy, &sealer).unwrap();
        (dir, library, folder, sealer)
    }

    fn count(library: &Library, sql: &str) -> i64 {
        library.with_zone(ZoneKind::Private, |c| Ok(c.query_row(sql, [], |r| r.get(0)).unwrap())).unwrap()
    }

    fn files_under(dir: &std::path::Path, part: &str) -> usize {
        let mut n = 0;
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p)
                } else if p.to_string_lossy().contains(part) {
                    n += 1;
                }
            }
        }
        n
    }

    #[test]
    fn deleting_an_item_moves_its_sealed_file_to_the_zone_trash_and_keeps_what_a_restore_needs() {
        let (dir, library, folder, sealer) = setup();
        let id: String =
            library.with_zone(ZoneKind::Private, |c| Ok(c.query_row("SELECT id FROM items WHERE folder_id = ?1", [&folder], |r| r.get(0)).unwrap())).unwrap();
        library.tag_items_across(std::slice::from_ref(&id), &["t".into()], &[ZoneKind::Private]).unwrap();
        library.zone_thumbnail(ZoneKind::Private, &id, &sealer).unwrap();
        library.delete_zone_item(ZoneKind::Private, &id).unwrap();
        library.delete_zone_item(ZoneKind::Private, &id).unwrap(); // again: ignored
        assert_eq!(count(&library, "SELECT COUNT(*) FROM items"), 1);
        let zone = dir.path().join(ZoneRegistry::load(&Layout::new(dir.path())).unwrap().find(ZoneKind::Private).unwrap().dir.clone());
        assert_eq!(files_under(&zone, "trash"), 2, "the sealed file and its thumbnail wait in the zone's trash");
        let note: String =
            library.with_zone(ZoneKind::Private, |c| Ok(c.query_row("SELECT payload FROM trash WHERE kind = 'item'", [], |r| r.get(0)).unwrap())).unwrap();
        assert!(note.contains("\"tags\":[\"t\"]") && note.contains("\"key\""));
        // Nothing of it was put in Public's trash.
        assert!(!dir.path().join("trash").exists() || dir.path().join("trash").read_dir().unwrap().next().is_none());
    }

    #[test]
    fn deleting_a_folder_takes_its_subfolders_and_items_and_nothing_outside() {
        let (_dir, library, folder, _) = setup();
        assert_eq!(library.delete_zone_folder(ZoneKind::Private, &folder).unwrap(), 2);
        assert_eq!(count(&library, "SELECT COUNT(*) FROM items"), 0);
        assert_eq!(count(&library, "SELECT COUNT(*) FROM folders"), 1, "only the zone root is left");
        assert_eq!(count(&library, "SELECT COUNT(*) FROM trash"), 3);
        assert!(matches!(library.delete_zone_folder(ZoneKind::Private, crate::PRIVATE_ROOT), Err(Error::InvalidRequest)));
    }

    #[test]
    fn purging_removes_only_what_is_older_than_the_limit_sealed_files_included() {
        let (dir, library, folder, _) = setup();
        library.delete_zone_folder(ZoneKind::Private, &folder).unwrap();
        assert_eq!(library.purge_zone_trash(ZoneKind::Private).unwrap(), 0);
        library.with_zone(ZoneKind::Private, |c| Ok(c.execute("UPDATE trash SET deleted = ?1", [now_millis() - (TRASH_DAYS + 1) * DAY_MS]).unwrap())).unwrap();
        assert_eq!(library.purge_zone_trash(ZoneKind::Private).unwrap(), 3);
        let zone = dir.path().join(ZoneRegistry::load(&Layout::new(dir.path())).unwrap().find(ZoneKind::Private).unwrap().dir.clone());
        assert_eq!(files_under(&zone, "trash"), 0);
        assert_eq!(files_under(&zone, "data"), 0);
    }

    #[test]
    fn opening_the_zone_again_purges_what_waited_past_the_limit_and_keeps_the_rest() {
        let (dir, library, folder, _) = setup();
        library.delete_zone_folder(ZoneKind::Private, &folder).unwrap();
        let old = now_millis() - (TRASH_DAYS + 1) * DAY_MS;
        library.with_zone(ZoneKind::Private, |c| Ok(c.execute("UPDATE trash SET deleted = ?1", [old]).unwrap())).unwrap();
        library.close_zone(ZoneKind::Private);
        library.open_zone(ZoneKind::Private, &[1; 32]).unwrap();
        assert_eq!(count(&library, "SELECT COUNT(*) FROM trash"), 0, "expired entries go when the zone is unlocked");
        let zone = dir.path().join(ZoneRegistry::load(&Layout::new(dir.path())).unwrap().find(ZoneKind::Private).unwrap().dir.clone());
        assert_eq!(files_under(&zone, "trash"), 0);
        // A recent delete survives the same unlock.
        let kept = library.create_zone_folder(ZoneKind::Private, root_of(ZoneKind::Private), "new").unwrap();
        library.delete_zone_folder(ZoneKind::Private, &kept).unwrap();
        library.close_zone(ZoneKind::Private);
        library.open_zone(ZoneKind::Private, &[1; 32]).unwrap();
        assert_eq!(count(&library, "SELECT COUNT(*) FROM trash"), 1);
    }

    #[test]
    fn renaming_a_zone_folder_and_titling_an_item_change_only_the_index() {
        let (_dir, library, folder, _) = setup();
        library.rename_zone_folder(ZoneKind::Private, &folder, "renamed").unwrap();
        let other = library.create_zone_folder(ZoneKind::Private, crate::PRIVATE_ROOT, "other").unwrap();
        assert!(matches!(library.rename_zone_folder(ZoneKind::Private, &other, "RENAMED"), Err(Error::NameTaken)));
        assert!(matches!(library.rename_zone_folder(ZoneKind::Private, crate::PRIVATE_ROOT, "x"), Err(Error::InvalidRequest)));
        let id: String = library.with_zone(ZoneKind::Private, |c| Ok(c.query_row("SELECT id FROM items LIMIT 1", [], |r| r.get(0)).unwrap())).unwrap();
        assert_eq!(library.set_zone_item_title(ZoneKind::Private, &id, "  My title ").unwrap(), "My title");
        assert_eq!(library.set_zone_item_title(ZoneKind::Private, &id, "").unwrap(), "p");
    }
}
