//! The trash screen: what was deleted, bringing it back, and deleting it for good.
//!
//! Every entry keeps a note (see trash.rs and zonetrash.rs) with what a restore needs: the item's row and
//! tags, or a folder's folders and items, and the path it had. A folder is one entry; the items of a protected
//! zone's folder are entries tied to it (`parent_entry`) and follow it. The trash of a locked zone cannot be
//! reached: it lives in the zone's encrypted index.

use std::fs;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;

use crate::error::{Error, Result};
use crate::ids::{self, PUBLIC_ROOT, root_id};
use crate::library::Library;
use crate::media;
use crate::model::{ItemKind, ZoneKind};
use crate::sealed::SealedReader;
use crate::sealer::{SealStream, Sealer};
use crate::zonetrash::vaults_in;

/// One line of the trash screen.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashEntry {
    pub id: String,
    /// `item` or `folder`.
    pub kind: String,
    pub name: String,
    /// Folder names from the zone root to where it was, joined with `/`. Empty for the root.
    pub path: String,
    pub deleted: i64,
    pub size: i64,
    pub modified: i64,
    pub width: i64,
    pub height: i64,
    pub tags: Vec<String>,
    /// How many items a folder held.
    pub items: u64,
    pub zone: ZoneKind,
    /// It has a password of its own. Then `items`, for a folder, and the size and dates, for a file, are 0, because what
    /// it holds cannot be known, and `name` is empty if that is hidden.
    pub vault: bool,
}

struct Row {
    id: String,
    kind: String,
    name: String,
    folder_id: Option<String>,
    note: Value,
}

fn text(note: &Value, key: &str) -> String {
    note.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}

fn number(note: &Value, key: &str) -> i64 {
    note.get(key).and_then(Value::as_i64).unwrap_or(0)
}

fn read_row(conn: &Connection, entry: &str) -> Result<Row> {
    if !ids::is_valid_id(entry) {
        return Err(Error::NotFound);
    }
    conn.query_row("SELECT id, kind, name, folder_id, payload FROM trash WHERE id = ?1", [entry], |r| {
        let payload: Option<String> = r.get(4)?;
        Ok(Row {
            id: r.get(0)?,
            kind: r.get(1)?,
            name: r.get(2)?,
            folder_id: r.get(3)?,
            note: payload.and_then(|p| serde_json::from_str(&p).ok()).unwrap_or(Value::Null),
        })
    })
    .map_err(Into::into)
}

/// The path of the folder that held an entry, as a list of names.
fn parent_names(note: &Value, folder_entry: bool) -> Vec<String> {
    let path = text(note, "path");
    let mut names: Vec<String> = path.split('/').filter(|n| !n.is_empty()).map(str::to_owned).collect();
    if folder_entry {
        names.pop();
    }
    names
}

fn child_folder(conn: &Connection, parent: &str, name: &str) -> Result<Option<String>> {
    Ok(conn.query_row("SELECT id FROM folders WHERE parent_id = ?1 AND name = ?2 COLLATE NOCASE", params![parent, name], |r| r.get(0)).optional()?)
}

fn folder_exists(conn: &Connection, id: &str) -> Result<bool> {
    let found: Option<i32> = conn.query_row("SELECT 1 FROM folders WHERE id = ?1", [id], |r| r.get(0)).optional()?;
    Ok(found.is_some())
}

/// The folder an entry goes back to: the one it came from, or, if that is gone, the same path made again
/// (found or created folder by folder) under the zone root.
fn ensure_folder(conn: &Connection, folder_id: Option<&str>, names: &[String], root: &str) -> Result<String> {
    if let Some(id) = folder_id
        && folder_exists(conn, id)?
    {
        return Ok(id.to_owned());
    }
    let mut current = root.to_owned();
    for name in names {
        current = match child_folder(conn, &current, name)? {
            Some(found) => found,
            None => {
                let id = ids::new_id();
                conn.execute("INSERT INTO folders (id, parent_id, name) VALUES (?1, ?2, ?3)", params![id, current, name])?;
                id
            }
        };
    }
    Ok(current)
}

/// A name not used by a folder under `parent` (and, for Public, by anything in `dir`).
fn free_folder_name(conn: &Connection, parent: &str, dir: Option<&Path>, wanted: &str) -> Result<String> {
    for n in 1..10_000 {
        let candidate = if n == 1 { wanted.to_owned() } else { format!("{wanted} ({n})") };
        if child_folder(conn, parent, &candidate)?.is_none() && dir.is_none_or(|d| !d.join(&candidate).exists()) {
            return Ok(candidate);
        }
    }
    Err(Error::NameTaken)
}

/// A file name not used by an item of `folder`. Disk is the caller's business.
fn free_item_name(conn: &Connection, folder: &str, wanted: &str, on_disk: impl Fn(&str) -> bool) -> Result<String> {
    let taken = |name: &str| -> Result<bool> {
        let found: Option<i32> =
            conn.query_row("SELECT 1 FROM items WHERE folder_id = ?1 AND file_name = ?2 COLLATE NOCASE", params![folder, name], |r| r.get(0)).optional()?;
        Ok(found.is_some() || on_disk(name))
    };
    if !taken(wanted)? {
        return Ok(wanted.to_owned());
    }
    for n in 2..10_000 {
        let candidate = crate::names::numbered(wanted, n);
        if !taken(&candidate)? {
            return Ok(candidate);
        }
    }
    Err(Error::NameTaken)
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}

/// Puts an item's row (and tags) back into an index. Returns false when its id is already there.
fn insert_item(conn: &Connection, note: &Value, id: &str, folder: &str, file_name: &str) -> Result<bool> {
    let key = note.get("key").and_then(Value::as_str).and_then(unhex);
    let added = conn.execute(
        "INSERT OR IGNORE INTO items (id, folder_id, file_name, title, kind, size, modified, added, width, height, hash, wrapped_key, duration)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            id,
            folder,
            file_name,
            text(note, "title"),
            text(note, "kind"),
            number(note, "size"),
            number(note, "modified"),
            number(note, "added"),
            number(note, "width"),
            number(note, "height"),
            text(note, "hash"),
            key,
            note.get("duration").and_then(Value::as_i64),
        ],
    )?;
    if added == 0 {
        return Ok(false);
    }
    let base = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros() as i64);
    if let Some(tags) = note.get("tags").and_then(Value::as_array) {
        for (i, tag) in tags.iter().filter_map(Value::as_str).enumerate() {
            let tag_id = crate::tags::tag_id(conn, tag, false)?;
            conn.execute("INSERT OR IGNORE INTO item_tags (item_id, tag_id, added) VALUES (?1, ?2, ?3)", params![id, tag_id, base + i as i64])?;
        }
    }
    if let Some(marks) = note.get("marks").and_then(Value::as_array) {
        for mark in marks {
            conn.execute("INSERT INTO marks (item_id, at_ms, name) VALUES (?1, ?2, ?3)", params![id, number(mark, "at"), text(mark, "name")])?;
        }
    }
    if let Some(at) = note.get("resume").and_then(Value::as_i64) {
        conn.execute("INSERT OR IGNORE INTO resume (item_id, at_ms) VALUES (?1, ?2)", params![id, at])?;
    }
    if let Some(settings) = note.get("eq").and_then(Value::as_str) {
        conn.execute("INSERT OR IGNORE INTO eq (item_id, settings) VALUES (?1, ?2)", params![id, settings])?;
    }
    Ok(true)
}

/// Puts a deleted folder's folders back, parents first. The top one takes `top_parent` and `top_name`.
fn insert_folders(conn: &Connection, note: &Value, top_parent: &str, top_name: &str) -> Result<()> {
    let root = text(note, "root");
    let mut pending: Vec<(String, String, String, i64)> = note
        .get("folders")
        .and_then(Value::as_array)
        .map(|list| list.iter().map(|f| (text(f, "id"), text(f, "parent"), text(f, "name"), number(f, "vault"))).collect())
        .unwrap_or_default();
    while !pending.is_empty() {
        let before = pending.len();
        let mut later = Vec::new();
        for (id, parent, name, vault) in pending {
            let (parent, name) = if id == root { (top_parent.to_owned(), top_name.to_owned()) } else { (parent, name) };
            if !folder_exists(conn, &parent)? {
                later.push((id, parent, name, vault));
                continue;
            }
            conn.execute("INSERT OR IGNORE INTO folders (id, parent_id, name, vault) VALUES (?1, ?2, ?3, ?4)", params![id, parent, name, vault])?;
        }
        if later.len() == before {
            break;
        }
        pending = later;
    }
    Ok(())
}

impl Library {
    /// What is in a zone's trash, newest first. A folder is one line, and so is an item deleted on its own.
    pub fn list_trash(&self, zone: ZoneKind) -> Result<Vec<TrashEntry>> {
        self.with_index(zone, |conn| {
            let mut stmt = conn.prepare(
                "SELECT t.id, t.kind, t.name, t.deleted, t.payload, (SELECT COUNT(*) FROM trash c WHERE c.parent_entry = t.id)
                 FROM trash t WHERE t.parent_entry IS NULL ORDER BY t.deleted DESC, t.id",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, i64>(5)?,
                ))
            })?;
            let mut entries = Vec::new();
            for row in rows {
                let (id, kind, name, deleted, payload, children) = row?;
                let note: Value = payload.and_then(|p| serde_json::from_str(&p).ok()).unwrap_or(Value::Null);
                let folder = kind == "folder";
                let root = note.get("folders").and_then(Value::as_array).and_then(|all| all.iter().find(|f| text(f, "id") == text(&note, "root")));
                let vault = root.map_or(0, |root| number(root, "vault"));
                let hidden = vault == crate::vault::NAME_HIDDEN;
                let file = root.filter(|_| vault == crate::filevault::FILE).map(|root| crate::filevault::Shown::read(&text(root, "name")));
                let path = if file.is_some() {
                    parent_names(&note, true).join("/")
                } else if hidden {
                    let mut names = parent_names(&note, true);
                    names.push(String::new());
                    names.join("/")
                } else {
                    text(&note, "path")
                };
                let items = if !folder {
                    0
                } else if zone == ZoneKind::Public {
                    note.get("items").and_then(Value::as_array).map_or(0, |l| l.len() as u64)
                } else {
                    children as u64
                };
                entries.push(TrashEntry {
                    id,
                    kind: if file.is_some() { "item".to_owned() } else { kind },
                    name: match &file {
                        Some(shown) => shown.name.as_ref().map(|(_, name)| name.clone()).unwrap_or_default(),
                        None if hidden => String::new(),
                        None => name,
                    },
                    path,
                    deleted,
                    size: number(&note, "size"),
                    modified: number(&note, "modified"),
                    width: number(&note, "width"),
                    height: number(&note, "height"),
                    tags: match file {
                        Some(shown) => shown.tags.unwrap_or_default(),
                        None => note
                            .get("tags")
                            .and_then(Value::as_array)
                            .map(|l| l.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                            .unwrap_or_default(),
                    },
                    items,
                    zone,
                    vault: vault > 0,
                });
            }
            Ok(entries)
        })
    }

    /// A zone and the folders with a password that are in it and in `open`. Together they show one trash.
    fn trashes(&self, zone: ZoneKind, open: &[ZoneKind]) -> Vec<ZoneKind> {
        [zone].into_iter().chain(self.open_vaults_in(zone).into_iter().filter(|vault| open.contains(vault))).collect()
    }

    /// The trash of a zone with what was deleted inside the folders with a password that the caller has open there.
    pub fn list_trash_across(&self, zone: ZoneKind, open: &[ZoneKind]) -> Result<Vec<TrashEntry>> {
        let mut all = self.list_trash(zone)?;
        for vault in self.trashes(zone, open).into_iter().skip(1) {
            // One that closed since adds nothing.
            let (Ok(entries), Ok(above)) = (self.list_trash(vault), self.vault_path(vault)) else { continue };
            all.extend(entries.into_iter().map(|entry| TrashEntry {
                zone,
                // That of a folder has its own name last, which is empty when it is hidden.
                path: if entry.kind == "folder" || !entry.path.is_empty() { [above.as_str(), &entry.path].join("/") } else { above.clone() },
                ..entry
            }));
        }
        all.sort_by(|a, b| b.deleted.cmp(&a.deleted).then_with(|| a.id.cmp(&b.id)));
        Ok(all)
    }

    /// Of the zones in [`Library::list_trash_across`], the one an entry is in.
    pub fn zone_of_trash(&self, zone: ZoneKind, entry: &str, open: &[ZoneKind]) -> ZoneKind {
        let has = |zone: &ZoneKind| self.with_index(*zone, |conn| read_row(conn, entry).map(drop)).is_ok();
        // A zone that is locked says so when it is asked.
        self.trashes(zone, open).into_iter().find(has).unwrap_or(zone)
    }

    /// Empties everything [`Library::list_trash_across`] lists.
    pub fn empty_trash_across(&self, zone: ZoneKind, open: &[ZoneKind]) -> Result<u64> {
        self.trashes(zone, open).into_iter().try_fold(0, |count, zone| Ok(count + self.empty_trash(zone)?))
    }

    /// Brings an entry (and, for a folder, everything it held) back where it was. If the folder it came from
    /// is gone, the same path is made again; a name that is taken gets a number.
    pub fn restore_trash(&self, zone: ZoneKind, entry: &str) -> Result<()> {
        let _files = self.files_lock();
        let done = match zone {
            ZoneKind::Public => {
                let conn = self.db();
                self.restore_public(&conn, entry)
            }
            zone => {
                let dir = self.zone_dir_name(zone)?;
                self.with_zone(zone, |conn| self.restore_zone(conn, &dir, zone, entry))
            }
        };
        self.unsettle();
        done
    }

    fn finish_public(&self, conn: &Connection, entry: &str) -> Result<()> {
        let _ = fs::remove_dir_all(self.layout.trash_dir(entry));
        let _ = fs::remove_file(self.layout.trash_thumb(entry));
        conn.execute("DELETE FROM trash WHERE id = ?1", [entry])?;
        Ok(())
    }

    fn restore_public(&self, conn: &Connection, entry: &str) -> Result<()> {
        let row = read_row(conn, entry)?;
        let source = self.layout.trash_dir(&row.id).join(&row.name);
        let folder = row.kind == "folder";
        // One with a password of its own never had a directory in Public.
        let locked = vaults_in(&row.note).iter().any(|own| own.to_string() == text(&row.note, "root"));
        if !locked && !source.exists() {
            return Err(Error::NotFound);
        }
        let names = parent_names(&row.note, folder);
        let parent = ensure_folder(conn, row.folder_id.as_deref(), &names, PUBLIC_ROOT)?;
        let parent_dir = self.folder_dir(conn, &parent)?;
        fs::create_dir_all(&parent_dir)?;
        if folder {
            let name = free_folder_name(conn, &parent, Some(&parent_dir), &row.name)?;
            if !locked {
                fs::rename(&source, parent_dir.join(&name))?;
            }
            insert_folders(conn, &row.note, &parent, &name)?;
            if let Some(items) = row.note.get("items").and_then(Value::as_array) {
                for note in items {
                    let (id, in_folder, file) = (text(note, "id"), text(note, "folder"), text(note, "name"));
                    if ids::is_valid_id(&id) && folder_exists(conn, &in_folder)? {
                        insert_item(conn, note, &id, &in_folder, &file)?;
                    }
                }
            }
        } else {
            let file = free_item_name(conn, &parent, &row.name, |n| parent_dir.join(n).exists())?;
            fs::rename(&source, parent_dir.join(&file))?;
            let id = text(&row.note, "id");
            if row.note.is_object() && ids::is_valid_id(&id) {
                insert_item(conn, &row.note, &id, &parent, &file)?;
            }
            // An entry from before notes were kept has no row to put back: the next scan finds the file.
        }
        self.finish_public(conn, entry)
    }

    fn restore_zone(&self, conn: &Connection, dir: &str, zone: ZoneKind, entry: &str) -> Result<()> {
        let row = read_row(conn, entry)?;
        let root = &*root_id(zone);
        if row.kind == "folder" {
            let names = parent_names(&row.note, true);
            let parent = ensure_folder(conn, row.folder_id.as_deref(), &names, root)?;
            let name = free_folder_name(conn, &parent, None, &row.name)?;
            insert_folders(conn, &row.note, &parent, &name)?;
            let children: Vec<String> = {
                let mut stmt = conn.prepare("SELECT id FROM trash WHERE parent_entry = ?1")?;
                stmt.query_map([entry], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
            };
            for child in children {
                self.restore_zone_item(conn, dir, root, &read_row(conn, &child)?)?;
            }
            conn.execute("DELETE FROM trash WHERE id = ?1", [entry])?;
            Ok(())
        } else {
            self.restore_zone_item(conn, dir, root, &row)
        }
    }

    fn restore_zone_item(&self, conn: &Connection, dir: &str, root: &str, row: &Row) -> Result<()> {
        let id = text(&row.note, "id");
        if !ids::is_valid_id(&id) {
            return Err(Error::NotFound);
        }
        let waiting = self.layout.zone_trash(dir, &row.id);
        let names = parent_names(&row.note, false);
        let target = ensure_folder(conn, row.folder_id.as_deref(), &names, root)?;
        let file = free_item_name(conn, &target, &row.name, |_| false)?;
        let (data, thumb) = (self.layout.zone_data(dir, &id), self.layout.zone_thumb(dir, &id));
        if waiting.join("data").exists() {
            fs::create_dir_all(data.parent().ok_or(Error::Database)?)?;
            fs::rename(waiting.join("data"), &data)?;
        }
        if waiting.join("thumb").exists()
            && let Some(parent) = thumb.parent()
        {
            let _ = fs::create_dir_all(parent);
            let _ = fs::rename(waiting.join("thumb"), &thumb);
        }
        match insert_item(conn, &row.note, &id, &target, &file) {
            Ok(true) => {}
            other => {
                // Put the sealed file back where it waited, so nothing is lost.
                if data.exists() {
                    let _ = fs::rename(&data, waiting.join("data"));
                }
                return other.and(Err(Error::InvalidRequest));
            }
        }
        let _ = fs::remove_dir_all(&waiting);
        conn.execute("DELETE FROM trash WHERE id = ?1", [&row.id])?;
        Ok(())
    }

    /// Deletes an entry for good, with whatever a folder entry held. Not undoable.
    pub fn purge_trash_entry(&self, zone: ZoneKind, entry: &str) -> Result<()> {
        if !ids::is_valid_id(entry) {
            return Err(Error::NotFound);
        }
        let _files = self.files_lock();
        let dir = if zone == ZoneKind::Public { String::new() } else { self.zone_dir_name(zone)? };
        self.with_index(zone, |conn| {
            self.destroy_vaults(&vaults_in(&read_row(conn, entry)?.note))?;
            let mut all: Vec<String> = {
                let mut stmt = conn.prepare("SELECT id FROM trash WHERE parent_entry = ?1")?;
                stmt.query_map([entry], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
            };
            all.push(entry.to_owned());
            for id in all {
                let waiting = if zone == ZoneKind::Public { self.layout.trash_dir(&id) } else { self.layout.zone_trash(&dir, &id) };
                if waiting.exists() {
                    fs::remove_dir_all(&waiting)?;
                }
                let _ = fs::remove_file(self.layout.trash_thumb(&id));
                conn.execute("DELETE FROM trash WHERE id = ?1", [&id])?;
            }
            Ok(())
        })
    }

    /// Deletes everything in a zone's trash for good. Returns how many lines it had.
    pub fn empty_trash(&self, zone: ZoneKind) -> Result<u64> {
        let entries = self.list_trash(zone)?;
        for entry in &entries {
            self.purge_trash_entry(zone, &entry.id)?;
        }
        Ok(entries.len() as u64)
    }

    /// Deletes one Public item without passing through the trash.
    pub fn delete_item_forever(&self, id: &str) -> Result<()> {
        match self.delete_item_entry(id)? {
            Some(entry) => self.purge_trash_entry(ZoneKind::Public, &entry),
            None => Ok(()),
        }
    }

    /// Deletes a Public folder and what it holds without passing through the trash. Returns the item count.
    pub fn delete_folder_forever(&self, id: &str) -> Result<u64> {
        let (count, entry) = self.delete_folder_entry(id)?;
        if let Some(entry) = entry {
            self.purge_trash_entry(ZoneKind::Public, &entry)?;
        }
        Ok(count)
    }

    /// Deletes one item of an open zone without passing through its trash.
    pub fn delete_zone_item_forever(&self, kind: ZoneKind, id: &str) -> Result<()> {
        match self.delete_zone_item_entry(kind, id)? {
            Some(entry) => self.purge_trash_entry(kind, &entry),
            None => Ok(()),
        }
    }

    /// Deletes a folder of an open zone, with what it holds, without passing through its trash.
    pub fn delete_zone_folder_forever(&self, kind: ZoneKind, id: &str) -> Result<u64> {
        let (count, entry) = self.delete_zone_folder_entry(kind, id)?;
        self.purge_trash_entry(kind, &entry)?;
        Ok(count)
    }

    /// The thumbnail of a trashed Public item, made from the file waiting in the trash and kept beside it.
    pub fn trash_thumbnail(&self, entry: &str) -> Result<(Vec<u8>, &'static str)> {
        let row = {
            let conn = self.db();
            read_row(&conn, entry)?
        };
        if row.kind != "item" {
            return Err(Error::NotFound);
        }
        let dest = self.layout.trash_thumb(&row.id);
        if !dest.is_file() {
            let source = self.layout.trash_dir(&row.id).join(&row.name);
            let (_, data) = self.decoder.thumbnail(media::read_file(&source)?, media::THUMB_EDGE)?;
            media::store_thumbnail(&dest, &data)?;
        }
        let data = fs::read(&dest)?;
        let mime = media::thumb_mime(&data[..data.len().min(8)]);
        Ok((data, mime))
    }

    /// The thumbnail of a trashed item of an open zone: opened from the sealed copy that waits in the trash,
    /// or made from the sealed original and sealed again.
    pub fn zone_trash_thumbnail(&self, kind: ZoneKind, entry: &str, sealer: &dyn Sealer) -> Result<(Vec<u8>, &'static str)> {
        let dir = self.zone_dir_name(kind)?;
        let row = Self::not_there(self.with_zone(kind, |conn| read_row(conn, entry)))?;
        let id = text(&row.note, "id");
        let wrapped = row.note.get("key").and_then(Value::as_str).and_then(unhex).ok_or(Error::NotFound)?;
        if row.kind != "item" || !ids::is_valid_id(&id) {
            return Err(Error::NotFound);
        }
        let waiting = self.layout.zone_trash(&dir, &row.id);
        let data = match fs::read(waiting.join("thumb")) {
            Ok(sealed) => sealer.open(kind, &id, SealStream::Thumbnail, &wrapped, &sealed)?,
            Err(_) => {
                // Nothing here draws a video or a song.
                if text(&row.note, "kind") != ItemKind::Image.as_str() {
                    return Err(Error::NotFound);
                }
                let original = SealedReader::new(&waiting.join("data"), kind, &id, wrapped.clone(), sealer)?.read_all(media::MAX_FILE)?;
                let (_, data) = self.decoder.thumbnail(original.to_vec(), media::THUMB_EDGE)?;
                let sealed = sealer.seal(kind, &id, SealStream::Thumbnail, &wrapped, &data)?;
                let _ = fs::write(waiting.join("thumb"), sealed);
                data
            }
        };
        let mime = media::thumb_mime(&data[..data.len().min(8)]);
        Ok((data, mime))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::root_of;
    use crate::layout::Layout;
    use crate::model::{ImportMode, ItemQuery, SortKey};
    use crate::sealer::testing::FakeSealer;
    use crate::zones::ZoneRegistry;
    use std::sync::Mutex;

    fn png() -> Vec<u8> {
        let mut bytes = Vec::new();
        image::DynamicImage::new_rgb8(4, 3).write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
        bytes
    }

    fn setup() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open_with(dir.path(), Box::new(crate::InProcessDecoder)).unwrap();
        let layout = Layout::new(dir.path());
        ZoneRegistry::load(&layout).unwrap().add(&layout, ZoneKind::Private).unwrap();
        library.open_zone(ZoneKind::Private, &[1; 32]).unwrap();
        (dir, library)
    }

    fn source(dir: &tempfile::TempDir, name: &str) -> std::path::PathBuf {
        let path = dir.path().join(name);
        fs::write(&path, png()).unwrap();
        path
    }

    fn query(folder: &str) -> ItemQuery {
        ItemQuery {
            folder_id: folder.to_owned(),
            text: String::new(),
            tags: vec![],
            any_tags: vec![],
            hidden_kinds: vec![],
            sort: SortKey::Name,
            seed: 0,
            deep: false,
        }
    }

    fn only_item(library: &Library, folder: &str) -> crate::Item {
        library.list_items(&query(folder), 0, 10).unwrap().items.remove(0)
    }

    #[test]
    fn a_public_item_comes_back_with_its_id_tags_and_file_and_can_be_drawn_while_it_waits() {
        let (dir, library) = setup();
        let folder = library.create_folder(PUBLIC_ROOT, "photos").unwrap();
        library.import(&folder, &[source(&dir, "a.png")], ImportMode::Copy).unwrap();
        let item = only_item(&library, &folder);
        library.tag_items(std::slice::from_ref(&item.id), &["trip".into()]).unwrap();
        library.delete_item(&item.id).unwrap();

        let list = library.list_trash(ZoneKind::Public).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].kind.as_str(), list[0].name.as_str(), list[0].path.as_str()), ("item", "a.png", "photos"));
        assert_eq!((list[0].tags.clone(), list[0].width, list[0].height), (vec!["trip".to_owned()], 4, 3));
        let (thumb, mime) = library.trash_thumbnail(&list[0].id).unwrap();
        assert!(!thumb.is_empty() && mime.starts_with("image/"));

        library.restore_trash(ZoneKind::Public, &list[0].id).unwrap();
        let back = only_item(&library, &folder);
        assert_eq!((back.id.as_str(), back.name.as_str()), (item.id.as_str(), "a.png"));
        assert_eq!(back.tags, vec!["trip".to_owned()]);
        assert!(dir.path().join("Public/photos/a.png").is_file());
        assert!(library.list_trash(ZoneKind::Public).unwrap().is_empty());
        assert!(!dir.path().join("trash").read_dir().unwrap().any(|e| e.is_ok()), "nothing is left waiting, thumbnail included");
    }

    #[test]
    fn a_restore_makes_the_lost_folder_again_and_numbers_a_name_that_is_taken() {
        let (dir, library) = setup();
        let outer = library.create_folder(PUBLIC_ROOT, "outer").unwrap();
        let inner = library.create_folder(&outer, "inner").unwrap();
        library.import(&inner, &[source(&dir, "a.png")], ImportMode::Copy).unwrap();
        let id = only_item(&library, &inner).id;
        library.delete_item(&id).unwrap();
        library.delete_folder(&outer).unwrap();
        let entry = library.list_trash(ZoneKind::Public).unwrap().into_iter().find(|e| e.kind == "item").unwrap();
        assert_eq!(entry.path, "outer/inner");
        // Something with the same name is there by then.
        let again = library.create_folder(PUBLIC_ROOT, "outer").unwrap();
        let again_inner = library.create_folder(&again, "inner").unwrap();
        library.import(&again_inner, &[source(&dir, "a.png")], ImportMode::Copy).unwrap();
        library.restore_trash(ZoneKind::Public, &entry.id).unwrap();
        let names: Vec<String> = library.list_items(&query(&again_inner), 0, 10).unwrap().items.into_iter().map(|i| i.name).collect();
        assert_eq!(names.len(), 2);
        assert!(names.contains(&"a.png".to_owned()) && names.contains(&"a (2).png".to_owned()));
        assert!(dir.path().join("Public/outer/inner/a (2).png").is_file());
    }

    #[test]
    fn a_public_folder_is_one_line_and_comes_back_whole() {
        let (dir, library) = setup();
        let album = library.create_folder(PUBLIC_ROOT, "album").unwrap();
        let sub = library.create_folder(&album, "sub").unwrap();
        library.import(&album, &[source(&dir, "a.png")], ImportMode::Copy).unwrap();
        library.import(&sub, &[source(&dir, "b.png")], ImportMode::Copy).unwrap();
        let ids: Vec<String> = [&album, &sub].iter().map(|f| only_item(&library, f).id).collect();
        library.tag_items(&ids[1..], &["deep".into()]).unwrap();
        library.delete_folder(&album).unwrap();
        let list = library.list_trash(ZoneKind::Public).unwrap();
        assert_eq!((list.len(), list[0].kind.as_str(), list[0].items, list[0].path.as_str()), (1, "folder", 2, "album"));

        library.restore_trash(ZoneKind::Public, &list[0].id).unwrap();
        assert_eq!(only_item(&library, &album).id, ids[0]);
        let deep = only_item(&library, &sub);
        assert_eq!((deep.id.as_str(), deep.tags.clone()), (ids[1].as_str(), vec!["deep".to_owned()]));
        assert!(dir.path().join("Public/album/sub/b.png").is_file());
    }

    #[test]
    fn deleting_for_good_leaves_nothing_in_the_trash_and_the_trash_can_be_emptied() {
        let (dir, library) = setup();
        let folder = library.create_folder(PUBLIC_ROOT, "f").unwrap();
        library.import(&folder, &[source(&dir, "a.png"), source(&dir, "b.png")], ImportMode::Copy).unwrap();
        let items = library.list_items(&query(&folder), 0, 10).unwrap().items;
        library.delete_item_forever(&items[0].id).unwrap();
        assert!(library.list_trash(ZoneKind::Public).unwrap().is_empty());
        assert!(!dir.path().join("trash").read_dir().unwrap().any(|e| e.is_ok()));
        library.delete_item(&items[1].id).unwrap();
        library.delete_folder_forever(&folder).unwrap();
        assert_eq!(library.list_trash(ZoneKind::Public).unwrap().len(), 1);
        assert_eq!(library.empty_trash(ZoneKind::Public).unwrap(), 1);
        assert!(!dir.path().join("trash").read_dir().unwrap().any(|e| e.is_ok()));
        assert!(matches!(library.purge_trash_entry(ZoneKind::Public, &items[0].id), Err(Error::NotFound)));
    }

    #[test]
    fn a_zone_folder_restores_with_its_items_and_its_own_trash_stays_out_of_reach_while_locked() {
        let (dir, library) = setup();
        let sealer = FakeSealer(Mutex::new(0));
        let root = root_of(ZoneKind::Private);
        let album = library.create_zone_folder(ZoneKind::Private, root, "album").unwrap();
        let sub = library.create_zone_folder(ZoneKind::Private, &album, "sub").unwrap();
        library.import_to_zone(ZoneKind::Private, &album, &[source(&dir, "a.png")], ImportMode::Copy, &sealer).unwrap();
        library.import_to_zone(ZoneKind::Private, &sub, &[source(&dir, "b.png")], ImportMode::Copy, &sealer).unwrap();
        let deep = library.list_items(&query(&sub), 0, 10).unwrap().items.remove(0);
        library.tag_items_across(std::slice::from_ref(&deep.id), &["secret".into()], &[ZoneKind::Private]).unwrap();
        library.delete_zone_folder(ZoneKind::Private, &album).unwrap();

        let list = library.list_trash(ZoneKind::Private).unwrap();
        assert_eq!((list.len(), list[0].kind.as_str(), list[0].items), (1, "folder", 2), "the items follow their folder");
        // The page of the trash needs the zone open.
        library.close_zone(ZoneKind::Private);
        assert!(matches!(library.list_trash(ZoneKind::Private), Err(Error::Locked)));
        assert!(matches!(library.restore_trash(ZoneKind::Private, &list[0].id), Err(Error::Locked)));
        library.open_zone(ZoneKind::Private, &[1; 32]).unwrap();

        library.restore_trash(ZoneKind::Private, &list[0].id).unwrap();
        assert!(library.list_trash(ZoneKind::Private).unwrap().is_empty());
        let back = library.list_items(&query(&sub), 0, 10).unwrap().items.remove(0);
        assert_eq!((back.id.as_str(), back.tags.clone()), (deep.id.as_str(), vec!["secret".to_owned()]));
        let (bytes, _) = library.zone_item_file(ZoneKind::Private, &back.id, &sealer).unwrap();
        assert_eq!(bytes.as_slice(), png().as_slice(), "the sealed file is where the index expects it");
        assert_eq!(library.list_items(&query(&album), 0, 10).unwrap().total, 1);
    }

    #[test]
    fn a_zone_item_is_drawn_in_the_trash_restored_or_deleted_for_good_without_touching_public() {
        let (dir, library) = setup();
        let sealer = FakeSealer(Mutex::new(0));
        let root = root_of(ZoneKind::Private);
        let folder = library.create_zone_folder(ZoneKind::Private, root, "f").unwrap();
        library.import_to_zone(ZoneKind::Private, &folder, &[source(&dir, "a.png"), source(&dir, "b.png")], ImportMode::Copy, &sealer).unwrap();
        let items = library.list_items(&query(&folder), 0, 10).unwrap().items;
        library.delete_zone_item(ZoneKind::Private, &items[0].id).unwrap();
        library.delete_zone_item_forever(ZoneKind::Private, &items[1].id).unwrap();
        let list = library.list_trash(ZoneKind::Private).unwrap();
        assert_eq!(list.len(), 1);
        let (thumb, mime) = library.zone_trash_thumbnail(ZoneKind::Private, &list[0].id, &sealer).unwrap();
        assert!(!thumb.is_empty() && mime.starts_with("image/"));
        assert!(library.list_trash(ZoneKind::Public).unwrap().is_empty());
        library.purge_trash_entry(ZoneKind::Private, &list[0].id).unwrap();
        assert!(library.list_trash(ZoneKind::Private).unwrap().is_empty());
        let zone = dir.path().join(ZoneRegistry::load(&Layout::new(dir.path())).unwrap().find(ZoneKind::Private).unwrap().dir.clone());
        assert!(!zone.join("trash").read_dir().unwrap().any(|e| e.is_ok()), "no sealed file is left behind");
    }
}
