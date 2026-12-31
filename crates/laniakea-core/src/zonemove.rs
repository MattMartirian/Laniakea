//! Moving items between zones (docs/protected-zones.md, step 8).
//!
//! Within one zone a move is a change in its index (the sealed file does not move). Between protected zones the sealed
//! file goes as it is and only its key is wrapped again (INV-D6). To or from Public the file is read (and decrypted if
//! it came from a protected zone), written to the target (and sealed if it goes to one), read back and compared, and
//! only then does the source disappear (INV-D4). A failure at any point leaves the original where it was.

use std::fs;
use std::io::Read;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::error::{Error, Result};
use crate::ids;
use crate::library::Library;
use crate::model::{VaultId, ZoneKind};
use crate::names::is_system_file;
use crate::played::Played;
use crate::sealer::Sealer;
use crate::wipe::wipe_file;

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

/// What one move did to a folder, with everything in it. Same fields as [`MovedItem`]; the tags are those of the files
/// inside.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MovedFolder {
    pub from: String,
    pub to: String,
    pub from_zone: ZoneKind,
    pub to_zone: ZoneKind,
    pub from_folder: String,
    pub tags: Vec<String>,
    pub new_tags: Vec<String>,
}

/// What became of what was asked to move. What was already in the folder is in neither count.
#[derive(Debug, Default, Serialize)]
pub struct MoveReport {
    /// Items that moved on their own. The ones inside a folder that moved are not listed.
    #[serde(rename = "items")]
    pub moved: Vec<MovedItem>,
    pub folders: Vec<MovedFolder>,
    /// What stayed where it was because it could not go there, such as a file another program has open.
    pub refused: u64,
    /// Originals that could not be deleted, though their copies arrived.
    pub kept: u64,
}

/// Everything about an item but its bytes, on its way from one zone to another.
#[derive(Default)]
pub(crate) struct Carried {
    pub(crate) file_name: String,
    pub(crate) title: String,
    pub(crate) kind: String,
    pub(crate) size: i64,
    pub(crate) modified: i64,
    pub(crate) added: i64,
    pub(crate) width: i64,
    pub(crate) height: i64,
    pub(crate) hash: String,
    /// In the order they were given.
    pub(crate) tags: Vec<String>,
    pub(crate) played: Played,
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
            played: Played::default(),
        })
    })?;
    let mut stmt = conn.prepare("SELECT t.name FROM item_tags it JOIN tags t ON t.id = it.tag_id WHERE it.item_id = ?1 ORDER BY it.added, t.id")?;
    carried.tags = stmt.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    carried.played = Played::read(conn, id)?;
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
    c.played.write(conn, id)
}

pub(crate) fn free_zone_name(conn: &Connection, folder: &str, wanted: &str) -> Result<String> {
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
        let plan = self.plan_move(item_ids, &[], folder_id, open)?;
        let mut report = self.move_plan(plan, true, sealer, &mut |_| {}).map_err(|stopped| stopped.error)?;
        report.refused += report.kept;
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
    pub(crate) fn forget_unused_tags(conn: &Connection, names: &[String]) -> Result<()> {
        for name in names {
            conn.execute(
                "DELETE FROM tags WHERE name = ?1 COLLATE NOCASE AND kept = 0 AND NOT EXISTS (SELECT 1 FROM item_tags WHERE tag_id = tags.id)",
                [name],
            )?;
        }
        Ok(())
    }

    pub(crate) fn move_within_zone(&self, zone: ZoneKind, id: &str, folder_id: &str) -> Result<bool> {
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

    /// Seals what `from` gives into `folder_id` of a protected zone, as the file `c` describes. Returns the name it got.
    pub(crate) fn write_sealed(&self, zone: ZoneKind, folder_id: &str, c: &Carried, from: &mut dyn Read, sealer: &dyn Sealer) -> Result<String> {
        let _files = self.files_lock();
        let id = ids::new_id();
        let (wrapped, hash) = self.seal_verified(zone, &id, from, sealer, &|_| Ok(()))?;
        let inserted = self.with_zone(zone, |conn| {
            if hash != c.hash {
                return Err(Error::VerifyFailed);
            }
            let name = free_zone_name(conn, folder_id, &c.file_name)?;
            insert(conn, &id, folder_id, &name, c, Some(&wrapped))?;
            Ok(name)
        });
        if inserted.is_err() {
            let _ = fs::remove_file(self.layout.zone_data(&self.zone_dir_name(zone)?, &id));
        }
        inserted
    }

    /// Takes an item out of its zone for good (its row, tags, order, sealed file and thumbnail). Only used
    /// after the copy elsewhere has been verified.
    pub(crate) fn remove_carried(&self, zone: ZoneKind, id: &str) -> Result<()> {
        let _files = self.files_lock();
        if zone == ZoneKind::Public {
            let conn = self.db();
            let path = self.item_path(&conn, id)?;
            // The file before its row: were it cut in between, the row still says there is something to delete.
            match wipe_file(&path) {
                Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err.into()),
                _ => {}
            }
            conn.execute("DELETE FROM items WHERE id = ?1", [id])?;
            for leftover in self.layout.thumb_leftovers(id) {
                let _ = wipe_file(&leftover);
            }
            return Ok(());
        }
        let dir = self.zone_dir_name(zone)?;
        self.with_zone(zone, |conn| {
            let _ = fs::remove_file(self.layout.zone_data(&dir, id));
            let _ = fs::remove_file(self.layout.zone_thumb(&dir, id));
            Ok(conn.execute("DELETE FROM items WHERE id = ?1", [id]).map(|_| ())?)
        })
    }

    /// Takes a folder whose content has moved to another zone out of its own. One that still holds something stays, and
    /// is not an error. Fails when it is empty and cannot be deleted.
    pub(crate) fn remove_emptied(&self, zone: ZoneKind, id: &str) -> Result<()> {
        let _files = self.files_lock();
        if let Some(own) = VaultId::parse(id).filter(|own| zone == ZoneKind::Vault(*own)) {
            // All that had a password of its own is out, so there is nothing left to protect.
            let sql = "SELECT EXISTS (SELECT 1 FROM items) OR EXISTS (SELECT 1 FROM folders WHERE parent_id IS NOT NULL)
                       OR EXISTS (SELECT 1 FROM trash) OR EXISTS (SELECT 1 FROM transfers)";
            let used: bool = self.with_zone(zone, |conn| Ok(conn.query_row(sql, [], |r| r.get(0))?))?;
            return if used { Ok(()) } else { self.drop_vault(own) };
        }
        self.with_index(zone, |conn| {
            let here: Option<bool> = conn.query_row("SELECT vault > 0 FROM folders WHERE id = ?1", [id], |r| r.get(0)).optional()?;
            let used: bool =
                conn.query_row("SELECT EXISTS (SELECT 1 FROM items WHERE folder_id = ?1) OR EXISTS (SELECT 1 FROM folders WHERE parent_id = ?1)", [id], |r| {
                    r.get(0)
                })?;
            if here.is_none() || used {
                return Ok(());
            }
            if zone == ZoneKind::Public && here == Some(false) {
                let dir = self.folder_dir(conn, id)?;
                // What the system leaves in a folder to draw it can hold small pictures of the files that were there.
                for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
                    if is_system_file(&entry.file_name().to_string_lossy()) {
                        let _ = wipe_file(&entry.path());
                    }
                }
                // The directory before its row, as with a file.
                match fs::remove_dir(&dir) {
                    Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err.into()),
                    _ => {}
                }
            }
            conn.execute("DELETE FROM folder_views WHERE folder_id = ?1", [id])?;
            conn.execute("DELETE FROM folders WHERE id = ?1", [id])?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::root_of;
    use crate::layout::Layout;
    use crate::sealer::testing::{BrokenSealer, FakeSealer};
    use crate::zones::ZoneRegistry;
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
            library.open_zone(kind, &[kind.number() + 1; 32]).unwrap();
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
    fn a_video_goes_to_a_zone_and_back_with_its_picture_and_what_the_player_knows() {
        let (dir, library, _) = setup();
        let sealer = FakeSealer(Mutex::new(0));
        let clip = dir.path().join("clip.mp4");
        let mut bytes = b"\0\0\0\x18ftypisom\0\0\x02\0".to_vec();
        bytes.extend((0..3_000_000u32).map(|n| (n % 251) as u8));
        fs::write(&clip, &bytes).unwrap();
        library.import(crate::PUBLIC_ROOT, &[&clip], crate::model::ImportMode::Copy).unwrap();
        let mut id: String = library.db().query_row("SELECT id FROM items WHERE kind = 'video'", [], |r| r.get(0)).unwrap();
        library.set_video_meta(&id, 1920, 1080, 60_000).unwrap();
        library.set_item_thumbnail(&id, png(), &sealer).unwrap();
        library.add_mark(&id, 7_000, "here").unwrap();
        library.set_following(&id, true, Some(9_000)).unwrap();
        library.set_eq_settings(&id, Some("{\"mode\":\"bass\"}")).unwrap();
        let picture = library.read_thumb(ZoneKind::Public, &id, &sealer).unwrap();

        for zone in [ZoneKind::Private, ZoneKind::Hidden, ZoneKind::Public] {
            let report = library.move_items_traced(std::slice::from_ref(&id), root_of(zone), &sealer, &BOTH).unwrap();
            assert_eq!((report.moved.len(), report.refused), (1, 0), "{zone:?}");
            id = report.moved[0].to.clone();
            assert_eq!(library.zone_of_item(&id), zone);
            assert_eq!(library.read_thumb(zone, &id, &sealer).unwrap(), picture);
            assert_eq!(library.marks(&id).unwrap().iter().map(|m| (m.at_ms, m.name.as_str())).collect::<Vec<_>>(), [(7_000, "here")]);
            assert_eq!(library.resume_point(&id).unwrap(), Some(9_000));
            assert_eq!(library.eq_settings(&id).unwrap().as_deref(), Some("{\"mode\":\"bass\"}"));
            let meta = library.with_item(&id, |c| Ok(c.query_row("SELECT width, duration FROM items WHERE id = ?1", [&id], |r| Ok((r.get(0)?, r.get(1)?)))?));
            assert_eq!(meta.unwrap(), (1920i64, 60_000i64));
        }
        assert!(fs::read(dir.path().join("Public/clip.mp4")).unwrap() == bytes);
        assert_eq!(library.move_items_traced(&[id], crate::PUBLIC_ROOT, &sealer, &BOTH).unwrap().refused, 0, "already there is not refused");
    }

    #[test]
    fn between_protected_zones_a_file_goes_as_it_is_and_takes_no_room() {
        let (_dir, library, id) = setup();
        let sealer = FakeSealer(Mutex::new(0));
        let id = library.move_items_traced(&[id], root_of(ZoneKind::Private), &sealer, &BOTH).unwrap().moved[0].to.clone();
        library.zone_thumbnail(ZoneKind::Private, &id, &sealer).unwrap();
        let places = |zone| {
            let dir = library.zone_dir_name(zone).unwrap();
            [library.layout.zone_data(&dir, &id), library.layout.zone_thumb(&dir, &id)]
        };
        let sealed = places(ZoneKind::Private).map(|path| fs::read(path).unwrap());
        assert_eq!(library.plan_move(std::slice::from_ref(&id), &[], root_of(ZoneKind::Hidden), &BOTH).unwrap().space_needed(), 0);
        let report = library.move_items_traced(std::slice::from_ref(&id), root_of(ZoneKind::Hidden), &sealer, &BOTH).unwrap();
        assert_eq!(report.moved[0].to, id);
        assert_eq!(places(ZoneKind::Hidden).map(|path| fs::read(path).unwrap()), sealed);
        assert!(places(ZoneKind::Private).iter().all(|path| !path.exists()));
        assert_eq!(library.zone_of_item(&id), ZoneKind::Hidden);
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
        let broken = BrokenSealer(FakeSealer(Mutex::new(0)));
        let (dir, library, id) = setup();
        assert_eq!(library.move_items_across(&[id], root_of(ZoneKind::Private), &broken, &BOTH).unwrap(), 0);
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
