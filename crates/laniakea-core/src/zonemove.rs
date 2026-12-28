//! Moving items between zones (docs/protected-zones.md, step 8).
//!
//! Within one zone a move is a change in its index (the sealed file does not move). Across zones the file is
//! read (and decrypted if it came from a protected zone), written to the target (and sealed if it goes to a
//! protected zone), read back and compared, and only then does the source disappear (INV-D4, D6). A failure at
//! any point leaves the original where it was.

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use zeroize::Zeroizing;

use crate::error::{Error, Result};
use crate::ids;
use crate::import::hash_file;
use crate::library::Library;
use crate::model::{ItemKind, ZoneKind};
use crate::sealer::{SealStream, Sealer};
use crate::wipe::wipe_file;
use crate::zones::ZoneRegistry;

/// Writes a file through a partial one, and returns once its bytes are on the disk and not only in a cache: the
/// original is destroyed after this.
pub(crate) fn write_durably(partial: &Path, dest: &Path, bytes: &[u8]) -> Result<()> {
    let written = File::create(partial).and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all())).and_then(|()| fs::rename(partial, dest));
    if let Err(err) = written {
        let _ = fs::remove_file(partial);
        return Err(err.into());
    }
    Ok(())
}

/// What one move did, so the app can say it and take it back.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MovedItem {
    /// The id before the move.
    pub from: String,
    /// The id after it. A move between zones makes a new item, so it differs there.
    pub to: String,
    pub from_zone: ZoneKind,
    pub to_zone: ZoneKind,
    /// The folder the item was in, to put it back.
    pub from_folder: String,
    pub tags: Vec<String>,
    /// Tags the target zone did not have before this move (the move made them visible there).
    pub new_tags: Vec<String>,
}

/// What became of the items asked to move. One that was already in the folder is in neither count.
#[derive(Debug, Default)]
pub struct MoveReport {
    pub moved: Vec<MovedItem>,
    /// Items that stayed where they were because they could not go there, such as a video into a protected zone.
    pub refused: u64,
}

/// An item with its bytes in the clear, in memory only, on its way from one zone to another.
pub(crate) struct Carried {
    file_name: String,
    title: String,
    kind: String,
    pub(crate) size: i64,
    pub(crate) modified: i64,
    added: i64,
    width: i64,
    height: i64,
    pub(crate) hash: String,
    /// In the order they were given.
    tags: Vec<String>,
    pub(crate) plain: Zeroizing<Vec<u8>>,
}

const META: &str = "SELECT file_name, title, kind, size, modified, added, width, height, hash FROM items WHERE id = ?1";

pub(crate) fn meta(conn: &Connection, id: &str) -> Result<Carried> {
    let mut carried = conn.query_row(META, [id], |r| {
        Ok(Carried {
            file_name: r.get(0)?,
            title: r.get(1)?,
            kind: r.get(2)?,
            size: r.get(3)?,
            modified: r.get(4)?,
            added: r.get(5)?,
            width: r.get(6)?,
            height: r.get(7)?,
            hash: r.get(8)?,
            tags: Vec::new(),
            plain: Zeroizing::new(Vec::new()),
        })
    })?;
    let mut stmt = conn.prepare("SELECT t.name FROM item_tags it JOIN tags t ON t.id = it.tag_id WHERE it.item_id = ?1 ORDER BY it.added, t.id")?;
    carried.tags = stmt.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(carried)
}

pub(crate) fn insert(conn: &Connection, id: &str, folder: &str, name: &str, c: &Carried, wrapped: Option<&[u8]>) -> Result<()> {
    conn.execute(
        "INSERT INTO items (id, folder_id, file_name, title, kind, size, modified, added, width, height, hash, wrapped_key)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![id, folder, name, c.title, c.kind, c.size, c.modified, c.added, c.width, c.height, c.hash, wrapped],
    )?;
    let base = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros() as i64);
    for (n, tag) in c.tags.iter().enumerate() {
        let tag_id = crate::tags::tag_id(conn, tag, false)?;
        conn.execute("INSERT OR IGNORE INTO item_tags (item_id, tag_id, added) VALUES (?1, ?2, ?3)", params![id, tag_id, base + n as i64])?;
    }
    Ok(())
}

fn free_zone_name(conn: &Connection, folder: &str, wanted: &str) -> Result<String> {
    let taken = |name: &str| -> Result<bool> {
        let found: Option<i32> =
            conn.query_row("SELECT 1 FROM items WHERE folder_id = ?1 AND file_name = ?2 COLLATE NOCASE", params![folder, name], |r| r.get(0)).optional()?;
        Ok(found.is_some())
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

impl Library {
    /// Moves items to a folder of any zone. `open` lists the protected zones the caller may touch; an item or
    /// folder of another zone is skipped as if it did not exist. Returns how many were moved.
    pub fn move_items_across(&self, item_ids: &[String], folder_id: &str, sealer: &dyn Sealer, open: &[ZoneKind]) -> Result<u64> {
        Ok(self.move_items_traced(item_ids, folder_id, sealer, open)?.moved.len() as u64)
    }

    /// Like [`Library::move_items_across`], but says what happened to each item that moved.
    pub fn move_items_traced(&self, item_ids: &[String], folder_id: &str, sealer: &dyn Sealer, open: &[ZoneKind]) -> Result<MoveReport> {
        let target = self.zone_of_folder(folder_id);
        if target != ZoneKind::Public && !open.contains(&target) {
            return Err(Error::NotFound);
        }
        self.with_index(target, |conn| Self::require_folder(conn, folder_id))?;
        let mut report = MoveReport::default();
        for id in item_ids.iter().filter(|id| ids::is_valid_id(id)) {
            let source = self.zone_of_item(id);
            if source != ZoneKind::Public && !open.contains(&source) {
                continue;
            }
            let from_folder = self
                .with_index(source, |conn| Ok(conn.query_row("SELECT folder_id FROM items WHERE id = ?1", [id], |r| r.get::<_, String>(0)).optional()?))
                .ok()
                .flatten();
            let Some(from_folder) = from_folder else { continue };
            let tags = self.with_index(source, |conn| Ok(meta(conn, id)?.tags)).unwrap_or_default();
            let (done, to, new_tags) = match (source, target) {
                (ZoneKind::Public, ZoneKind::Public) => (self.move_items(std::slice::from_ref(id), folder_id).map(|n| n > 0), id.clone(), Vec::new()),
                (s, t) if s == t => (self.move_within_zone(s, id, folder_id), id.clone(), Vec::new()),
                (s, t) => match self.transfer(s, t, id, folder_id, sealer) {
                    Ok((new_id, new_tags)) => (Ok(true), new_id, new_tags),
                    Err(err) => (Err(err), String::new(), Vec::new()),
                },
            };
            match done {
                Ok(true) => report.moved.push(MovedItem { from: id.clone(), to, from_zone: source, to_zone: target, from_folder, tags, new_tags }),
                Ok(false) => {}
                Err(_) => report.refused += 1,
            }
        }
        self.unsettle();
        // The journal of the Public index still holds the rows that left it; it is emptied at once.
        if report.moved.iter().any(|m| m.from_zone == ZoneKind::Public && m.to_zone != ZoneKind::Public) {
            self.with_index(ZoneKind::Public, crate::db::flush)?;
        }
        Ok(report)
    }

    /// Removes tags a move made in `zone` and that no file there uses, so taking a move back leaves no trace of
    /// the names in the more visible zone. A tag that has files, or that was there before, stays.
    pub fn forget_new_tags(&self, zone: ZoneKind, names: &[String]) -> Result<u64> {
        self.with_index(zone, |conn| {
            let mut gone = 0;
            for name in names {
                gone += conn
                    .execute("DELETE FROM tags WHERE name = ?1 COLLATE NOCASE AND NOT EXISTS (SELECT 1 FROM item_tags WHERE tag_id = tags.id)", [name])?
                    as u64;
            }
            Ok(gone)
        })
    }

    /// Drops the tags no file uses any more, except those the user made or kept on purpose.
    fn forget_unused_tags(conn: &Connection, names: &[String]) -> Result<()> {
        for name in names {
            conn.execute(
                "DELETE FROM tags WHERE name = ?1 COLLATE NOCASE AND kept = 0 AND NOT EXISTS (SELECT 1 FROM item_tags WHERE tag_id = tags.id)",
                [name],
            )?;
        }
        Ok(())
    }

    fn move_within_zone(&self, zone: ZoneKind, id: &str, folder_id: &str) -> Result<bool> {
        let _files = self.files_lock();
        self.with_zone(zone, |conn| {
            let (name, current): (String, String) =
                conn.query_row("SELECT file_name, folder_id FROM items WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            if current == folder_id {
                return Ok(false);
            }
            let name = free_zone_name(conn, folder_id, &name)?;
            conn.execute("UPDATE items SET folder_id = ?1, file_name = ?2, position = NULL WHERE id = ?3", params![folder_id, name, id])?;
            conn.execute("DELETE FROM view_order WHERE item_id = ?1", [id])?;
            Ok(true)
        })
    }

    fn read_carried(&self, zone: ZoneKind, id: &str, sealer: &dyn Sealer) -> Result<Carried> {
        let mut carried = self.with_index(zone, |conn| meta(conn, id))?;
        // A protected zone seals a file whole, in memory: a video would not fit, and audio waits for the
        // block format that lets it be played without opening the whole file (0.2), so both stay where they are.
        if carried.kind == ItemKind::Video.as_str() || carried.kind == ItemKind::Audio.as_str() {
            return Err(Error::Unsupported);
        }
        carried.plain = match zone {
            ZoneKind::Public => {
                let path = self.with_index(zone, |conn| self.item_path(conn, id))?;
                Zeroizing::new(crate::media::read_file(&path)?)
            }
            _ => self.open_zone_item(zone, id, sealer)?,
        };
        // One found by a scan has no hash yet, and the copy is compared with it.
        if carried.hash.is_empty() {
            carried.hash = blake3::hash(&carried.plain).to_hex().to_string();
        }
        Ok(carried)
    }

    /// Writes `c` into `folder_id` of `zone` and returns once it has been read back and matched.
    /// Returns the new id and where it went, so a failed later step can undo it.
    pub(crate) fn write_carried(&self, zone: ZoneKind, folder_id: &str, c: &Carried, sealer: &dyn Sealer) -> Result<(String, std::path::PathBuf)> {
        let _files = self.files_lock();
        let wanted = c.file_name.clone();
        if zone == ZoneKind::Public {
            let conn = self.db();
            let dir = self.folder_dir(&conn, folder_id)?;
            fs::create_dir_all(&dir)?;
            let name = Self::free_file_name(&conn, folder_id, &dir, &wanted)?;
            let dest = dir.join(&name);
            let partial = dir.join(format!(".{name}.part"));
            write_durably(&partial, &dest, &c.plain)?;
            if hash_file(&dest)? != c.hash {
                let _ = fs::remove_file(&dest);
                return Err(Error::VerifyFailed);
            }
            let id = ids::new_id();
            if let Err(err) = insert(&conn, &id, folder_id, &name, c, None) {
                let _ = fs::remove_file(&dest);
                return Err(err);
            }
            return Ok((id, dest));
        }
        let id = ids::new_id();
        let wrapped = sealer.new_file_key(zone, &id)?;
        let sealed = sealer.seal(zone, &id, SealStream::Content, &wrapped, &c.plain)?;
        let dir = ZoneRegistry::load(&self.layout)?.find(zone).ok_or(Error::NotFound)?.dir.clone();
        let dest = self.layout.zone_data(&dir, &id);
        fs::create_dir_all(dest.parent().ok_or(Error::Database)?)?;
        let partial = dest.with_extension("part");
        write_durably(&partial, &dest, &sealed)?;
        let matches = fs::read(&dest)
            .map_err(Error::from)
            .and_then(|bytes| sealer.open(zone, &id, SealStream::Content, &wrapped, &bytes))
            .is_ok_and(|opened| blake3::hash(&opened).to_hex().to_string() == c.hash);
        if !matches {
            let _ = fs::remove_file(&dest);
            return Err(Error::VerifyFailed);
        }
        let inserted = self.with_zone(zone, |conn| {
            let name = free_zone_name(conn, folder_id, &wanted)?;
            insert(conn, &id, folder_id, &name, c, Some(&wrapped))
        });
        if let Err(err) = inserted {
            let _ = fs::remove_file(&dest);
            return Err(err);
        }
        Ok((id, dest))
    }

    /// Takes an item out of its zone for good (its row, tags, order, sealed file and thumbnail). Only used
    /// after the copy elsewhere has been verified.
    fn remove_carried(&self, zone: ZoneKind, id: &str) -> Result<()> {
        let _files = self.files_lock();
        if zone == ZoneKind::Public {
            let conn = self.db();
            let path = self.item_path(&conn, id)?;
            conn.execute("DELETE FROM items WHERE id = ?1", [id])?;
            let _ = wipe_file(&path);
            for leftover in self.layout.thumb_leftovers(id) {
                let _ = wipe_file(&leftover);
            }
            return Ok(());
        }
        let dir = ZoneRegistry::load(&self.layout)?.find(zone).ok_or(Error::NotFound)?.dir.clone();
        self.with_zone(zone, |conn| Ok(conn.execute("DELETE FROM items WHERE id = ?1", [id]).map(|_| ())?))?;
        let _ = fs::remove_file(self.layout.zone_data(&dir, id));
        let _ = fs::remove_file(self.layout.zone_thumb(&dir, id));
        Ok(())
    }

    /// Returns the new id and the tags the target did not have.
    fn transfer(&self, from: ZoneKind, to: ZoneKind, id: &str, folder_id: &str, sealer: &dyn Sealer) -> Result<(String, Vec<String>)> {
        let carried = self.read_carried(from, id, sealer)?;
        let known: Vec<String> = self.with_index(to, |conn| {
            let mut stmt = conn.prepare("SELECT name FROM tags")?;
            Ok(stmt.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<_>>()?)
        })?;
        let new_tags: Vec<String> = carried.tags.iter().filter(|tag| !known.iter().any(|k| k.to_lowercase() == tag.to_lowercase())).cloned().collect();
        let (new_id, written) = self.write_carried(to, folder_id, &carried, sealer)?;
        // The new row has to survive a power cut before the original is destroyed.
        self.with_index(to, crate::db::flush)?;
        for tag in &new_tags {
            let color: Result<Option<String>> =
                self.with_index(from, |conn| Ok(conn.query_row("SELECT color FROM tags WHERE name = ?1 COLLATE NOCASE", [tag], |r| r.get(0))?));
            if let Ok(color) = color {
                let _ = self.with_index(to, |conn| Self::set_tag_color_in(conn, tag, color.as_deref()));
            }
        }
        if let Err(err) = self.remove_carried(from, id) {
            // Two copies are better than none, but the user asked for one: take the new one back out.
            let _ = fs::remove_file(written);
            return Err(err);
        }
        // A tag the moved file was the last to use would still tell what it was about.
        if from.is_more_visible_than(to) {
            self.with_index(from, |conn| Self::forget_unused_tags(conn, &carried.tags))?;
        }
        Ok((new_id, new_tags))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::root_of;
    use crate::layout::Layout;
    use crate::sealer::testing::FakeSealer;
    use std::sync::Mutex;

    fn png() -> Vec<u8> {
        let mut bytes = Vec::new();
        image::DynamicImage::new_rgb8(4, 3).write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
        bytes
    }

    /// A library with both protected zones open and one Public image called `pic.png`, tagged `holiday`.
    fn setup() -> (tempfile::TempDir, Library, String) {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open_with(dir.path(), Box::new(crate::InProcessDecoder)).unwrap();
        let layout = Layout::new(dir.path());
        for kind in [ZoneKind::Private, ZoneKind::Hidden] {
            ZoneRegistry::load(&layout).unwrap().add(&layout, kind).unwrap();
            library.open_zone(kind, &[kind as u8 + 1; 32]).unwrap();
        }
        let source = dir.path().join("pic.png");
        fs::write(&source, png()).unwrap();
        library.import(crate::PUBLIC_ROOT, &[&source], crate::model::ImportMode::Copy).unwrap();
        fs::remove_file(&source).ok();
        let id: String = library.db().query_row("SELECT id FROM items", [], |r| r.get(0)).unwrap();
        library.tag_items(std::slice::from_ref(&id), &["holiday".into(), "sun".into()]).unwrap();
        (dir, library, id)
    }

    fn names(library: &Library, zone: ZoneKind) -> Vec<String> {
        library
            .with_index(zone, |c| {
                Ok(c.prepare("SELECT file_name FROM items ORDER BY file_name")
                    .unwrap()
                    .query_map([], |r| r.get(0))
                    .unwrap()
                    .collect::<std::result::Result<_, _>>()
                    .unwrap())
            })
            .unwrap()
    }

    const BOTH: [ZoneKind; 2] = [ZoneKind::Private, ZoneKind::Hidden];

    #[test]
    fn a_video_stays_in_public_because_a_protected_zone_seals_files_whole_in_memory() {
        let (dir, library, _) = setup();
        let sealer = FakeSealer(Mutex::new(0));
        let clip = dir.path().join("clip.mp4");
        let mut bytes = vec![0, 0, 0, 0x18, b'f', b't', b'y', b'p', b'i', b's', b'o', b'm', 0, 0, 2, 0];
        bytes.extend_from_slice(&[1u8; 64]);
        fs::write(&clip, bytes).unwrap();
        library.import(crate::PUBLIC_ROOT, &[&clip], crate::model::ImportMode::Copy).unwrap();
        let id: String = library.db().query_row("SELECT id FROM items WHERE kind = 'video'", [], |r| r.get(0)).unwrap();

        let report = library.move_items_traced(std::slice::from_ref(&id), root_of(ZoneKind::Private), &sealer, &BOTH).unwrap();
        assert_eq!((report.moved.len(), report.refused), (0, 1));
        // Already there is not the same as refused.
        let report = library.move_items_traced(&[id], crate::PUBLIC_ROOT, &sealer, &BOTH).unwrap();
        assert_eq!((report.moved.len(), report.refused), (0, 0));
        assert!(dir.path().join("Public/clip.mp4").is_file());
        assert!(names(&library, ZoneKind::Private).is_empty());
    }

    #[test]
    fn a_file_added_from_the_explorer_can_go_to_a_zone_too() {
        let (dir, library, _) = setup();
        let sealer = FakeSealer(Mutex::new(0));
        fs::write(dir.path().join("Public/dropped.png"), png()).unwrap();
        library.scan().unwrap();
        let id: String = library.db().query_row("SELECT id FROM items WHERE file_name = 'dropped.png'", [], |r| r.get(0)).unwrap();
        assert_eq!(library.move_items_across(&[id], root_of(ZoneKind::Private), &sealer, &BOTH).unwrap(), 1);
        assert_eq!(names(&library, ZoneKind::Private), ["dropped.png"]);
    }

    #[test]
    fn an_item_goes_from_public_to_a_zone_and_to_another_and_back_keeping_bytes_and_tags() {
        let (dir, library, id) = setup();
        let sealer = FakeSealer(Mutex::new(0));
        let pic = std::fs::read(dir.path().join("Public/pic.png")).unwrap();

        // Public -> Private
        assert_eq!(library.move_items_across(&[id], root_of(ZoneKind::Private), &sealer, &BOTH).unwrap(), 1);
        assert!(names(&library, ZoneKind::Public).is_empty() && !dir.path().join("Public/pic.png").exists());
        assert_eq!(names(&library, ZoneKind::Private), ["pic.png"]);
        let private_id: String = library.with_zone(ZoneKind::Private, |c| Ok(c.query_row("SELECT id FROM items", [], |r| r.get(0)).unwrap())).unwrap();
        let tags: Vec<String> = library
            .with_zone(ZoneKind::Private, |c| {
                Ok(c.prepare("SELECT t.name FROM item_tags i JOIN tags t ON t.id = i.tag_id ORDER BY i.added")
                    .unwrap()
                    .query_map([], |r| r.get(0))
                    .unwrap()
                    .collect::<std::result::Result<_, _>>()
                    .unwrap())
            })
            .unwrap();
        assert_eq!(tags, ["holiday", "sun"]);
        assert_eq!(library.zone_item_file(ZoneKind::Private, &private_id, &sealer).unwrap().0.as_slice(), pic.as_slice());

        // Private -> Hidden: the Private file and row are gone, the Hidden one reads back.
        assert_eq!(library.move_items_across(&[private_id], root_of(ZoneKind::Hidden), &sealer, &BOTH).unwrap(), 1);
        assert!(names(&library, ZoneKind::Private).is_empty());
        let hidden_id: String = library.with_zone(ZoneKind::Hidden, |c| Ok(c.query_row("SELECT id FROM items", [], |r| r.get(0)).unwrap())).unwrap();
        assert_eq!(library.zone_item_file(ZoneKind::Hidden, &hidden_id, &sealer).unwrap().0.as_slice(), pic.as_slice());

        // Hidden -> Public: a real file again, with its tags.
        let folder = library.create_folder(crate::PUBLIC_ROOT, "Back").unwrap();
        assert_eq!(library.move_items_across(&[hidden_id], &folder, &sealer, &BOTH).unwrap(), 1);
        assert!(names(&library, ZoneKind::Hidden).is_empty());
        assert_eq!(fs::read(dir.path().join("Public/Back/pic.png")).unwrap(), pic);
        let back: String = library.db().query_row("SELECT id FROM items", [], |r| r.get(0)).unwrap();
        assert_eq!(library.db().query_row("SELECT COUNT(*) FROM item_tags WHERE item_id = ?1", [&back], |r| r.get::<_, i64>(0)).unwrap(), 2);
    }

    #[test]
    fn a_traced_move_says_what_moved_and_which_tags_became_visible_and_undoing_it_leaves_no_tag_behind() {
        let (_dir, library, id) = setup();
        let sealer = FakeSealer(Mutex::new(0));
        let private = root_of(ZoneKind::Private);
        // Public -> Private: a less visible zone, the tags are new there but nothing becomes more visible.
        let first = library.move_items_traced(std::slice::from_ref(&id), private, &sealer, &BOTH).unwrap().moved;
        assert_eq!(first.len(), 1);
        assert_eq!((first[0].from_zone, first[0].to_zone), (ZoneKind::Public, ZoneKind::Private));
        assert_eq!(first[0].from_folder, crate::PUBLIC_ROOT);
        assert_ne!(first[0].from, first[0].to);
        assert_eq!(first[0].tags, ["holiday", "sun"]);
        assert_eq!(first[0].new_tags, ["holiday", "sun"]);
        // Public forgot both names with the file, so moving back makes them visible there again, and says so.
        let back = library.move_items_traced(&[first[0].to.clone()], crate::PUBLIC_ROOT, &sealer, &BOTH).unwrap().moved;
        assert_eq!(back[0].new_tags, ["holiday", "sun"]);
        library.tag_items(&[back[0].to.clone()], &["secret".into()]).unwrap();
        let again = library.move_items_traced(&[back[0].to.clone()], private, &sealer, &BOTH).unwrap().moved;
        let there = library.move_items_traced(&[again[0].to.clone()], crate::PUBLIC_ROOT, &sealer, &BOTH).unwrap().moved;
        assert_eq!(there[0].new_tags, ["holiday", "sun", "secret"]);
        let tag_names = |zone| -> Vec<String> {
            library
                .with_index(zone, |c| {
                    Ok(c.prepare("SELECT name FROM tags ORDER BY name")
                        .unwrap()
                        .query_map([], |r| r.get(0))
                        .unwrap()
                        .collect::<std::result::Result<_, _>>()
                        .unwrap())
                })
                .unwrap()
        };
        assert!(tag_names(ZoneKind::Public).contains(&"secret".to_owned()));
        // Moving the file out of Public takes the names with it; there is nothing left to forget.
        let gone = library.move_items_traced(&[there[0].to.clone()], root_of(ZoneKind::Hidden), &sealer, &BOTH).unwrap().moved;
        assert_eq!(library.forget_new_tags(ZoneKind::Public, &["secret".into(), "nonexistent".into()]).unwrap(), 0);
        assert!(!tag_names(ZoneKind::Public).contains(&"secret".to_owned()));
        assert_eq!(gone[0].new_tags, ["holiday", "sun", "secret"]);
        // A tag still in use is never forgotten.
        library.tag_items(&[gone[0].to.clone()], &["live".into()]).unwrap();
        assert_eq!(library.forget_new_tags(ZoneKind::Hidden, &["holiday".into()]).unwrap(), 0);
    }

    #[test]
    fn nothing_is_left_behind_in_the_zone_a_file_left() {
        let (dir, library, id) = setup();
        let sealer = FakeSealer(Mutex::new(0));
        library.move_items_across(&[id], root_of(ZoneKind::Private), &sealer, &BOTH).unwrap();
        let private_id: String = library.with_zone(ZoneKind::Private, |c| Ok(c.query_row("SELECT id FROM items", [], |r| r.get(0)).unwrap())).unwrap();
        library.zone_thumbnail(ZoneKind::Private, &private_id, &sealer).unwrap();
        library.move_items_across(&[private_id], crate::PUBLIC_ROOT, &sealer, &BOTH).unwrap();
        let zone = ZoneRegistry::load(&Layout::new(dir.path())).unwrap().find(ZoneKind::Private).unwrap().dir.clone();
        let mut left = Vec::new();
        let mut stack = vec![dir.path().join(zone)];
        while let Some(d) = stack.pop() {
            for e in fs::read_dir(d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() { stack.push(p) } else { left.push(p) }
            }
        }
        let leftovers: Vec<_> = left.iter().filter(|p| p.to_string_lossy().contains("data") || p.to_string_lossy().contains("thumbs")).collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    #[test]
    fn no_file_of_the_library_names_what_moved_into_a_zone_even_while_it_is_open() {
        let (dir, library, _) = setup();
        let sealer = FakeSealer(Mutex::new(0));
        let mut ids = Vec::new();
        for n in 0..40 {
            let source = dir.path().join(format!("canary-moved-{n:02}.png"));
            fs::write(&source, png()).unwrap();
            library.import(crate::PUBLIC_ROOT, &[&source], crate::model::ImportMode::Move).unwrap();
        }
        {
            let conn = library.db();
            let mut stmt = conn.prepare("SELECT id FROM items WHERE file_name LIKE 'canary%'").unwrap();
            ids.extend(stmt.query_map([], |r| r.get::<_, String>(0)).unwrap().map(std::result::Result::unwrap));
        }
        for id in &ids {
            library.thumbnail(id).unwrap();
        }
        library.tag_items(&ids, &["canary-moved-tag".into()]).unwrap();
        assert_eq!(library.move_items_across(&ids, root_of(ZoneKind::Private), &sealer, &BOTH).unwrap(), 40);

        let mut stack = vec![dir.path().to_path_buf()];
        while let Some(folder) = stack.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let bytes = fs::read(&path).unwrap();
                assert!(!path.to_string_lossy().contains("canary-moved"), "{}", path.display());
                assert!(!bytes.windows(12).any(|w| w == b"canary-moved"), "named in {}", path.display());
            }
        }
    }

    #[test]
    fn a_tag_takes_its_colour_along_and_stays_in_public_only_if_a_file_there_uses_it_or_it_was_kept() {
        let (_dir, library, id) = setup();
        let sealer = FakeSealer(Mutex::new(0));
        library.set_tag_color("sun", Some("#123456")).unwrap();
        library.keep_tag("holiday").unwrap();
        library.move_items_across(&[id], root_of(ZoneKind::Private), &sealer, &BOTH).unwrap();
        let public: Vec<String> = library.list_all_tags_across(&[]).unwrap().into_iter().map(|t| t.name).collect();
        assert_eq!(public, ["holiday"], "the tag kept on purpose stays, the other went with its file");
        let sun = library.list_all_tags_across(&BOTH).unwrap().into_iter().find(|t| t.name == "sun").unwrap();
        assert_eq!(sun.color.as_deref(), Some("#123456"));
    }

    #[test]
    fn a_failed_seal_leaves_the_original_and_adds_nothing() {
        struct Broken;
        impl Sealer for Broken {
            fn new_file_key(&self, _: ZoneKind, _: &str) -> Result<Vec<u8>> {
                Ok(vec![1])
            }
            fn seal(&self, _: ZoneKind, _: &str, _: SealStream, _: &[u8], _: &[u8]) -> Result<Vec<u8>> {
                Ok(vec![0; 4])
            }
            fn open(&self, _: ZoneKind, _: &str, _: SealStream, _: &[u8], _: &[u8]) -> Result<Vec<u8>> {
                Ok(vec![9])
            }
        }
        let (dir, library, id) = setup();
        assert_eq!(library.move_items_across(&[id], root_of(ZoneKind::Private), &Broken, &BOTH).unwrap(), 0);
        assert!(dir.path().join("Public/pic.png").exists());
        assert_eq!(names(&library, ZoneKind::Public), ["pic.png"]);
        assert!(names(&library, ZoneKind::Private).is_empty());
    }

    #[test]
    fn a_move_inside_a_zone_only_changes_its_index_and_a_closed_zone_is_off_limits() {
        let (_dir, library, id) = setup();
        let sealer = FakeSealer(Mutex::new(0));
        library.move_items_across(&[id], root_of(ZoneKind::Private), &sealer, &BOTH).unwrap();
        let private_id: String = library.with_zone(ZoneKind::Private, |c| Ok(c.query_row("SELECT id FROM items", [], |r| r.get(0)).unwrap())).unwrap();
        let folder = library.create_zone_folder(ZoneKind::Private, root_of(ZoneKind::Private), "album").unwrap();
        assert_eq!(library.move_items_across(std::slice::from_ref(&private_id), &folder, &sealer, &BOTH).unwrap(), 1);
        let in_folder: i64 = library
            .with_zone(ZoneKind::Private, |c| Ok(c.query_row("SELECT COUNT(*) FROM items WHERE folder_id = ?1", [&folder], |r| r.get(0)).unwrap()))
            .unwrap();
        assert_eq!(in_folder, 1);
        assert_eq!(library.zone_item_file(ZoneKind::Private, &private_id, &sealer).unwrap().1, "image/png");
        // The session has Private closed: neither the item nor the target folder exist for it.
        assert_eq!(library.move_items_across(&[private_id], crate::PUBLIC_ROOT, &sealer, &[]).unwrap(), 0);
        assert!(matches!(library.move_items_across(&[], &folder, &sealer, &[]), Err(Error::NotFound)));
    }
}
