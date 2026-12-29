//! What a cut left behind in a library of 0.1, before bringing files in was one transaction (`transfer.rs`): copies that
//! were not finished, encrypted files no index knows, and thumbnails of items that are gone.
//!
//! It is looked for once, the first time this version opens an index made by an earlier one. Only what cannot be of use
//! to anybody goes: the key of an encrypted file is only in the index, so one the index does not name cannot be opened
//! again. Whatever does not look like a file of ours is left alone.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::error::Result;
use crate::ids;
use crate::library::Library;
use crate::model::ZoneKind;
use crate::names::is_partial;
use crate::wipe::wipe_file;

/// The ids an index still needs the files of: its items, and whatever the notes of its trash name. A restore that was
/// cut leaves the file back in its place with only the note knowing its key.
fn known_ids(conn: &Connection) -> Result<HashSet<String>> {
    let column = |sql: &str| -> Result<Vec<Option<String>>> { Ok(conn.prepare(sql)?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?) };
    let mut known: HashSet<String> = column("SELECT id FROM items")?.into_iter().flatten().collect();
    for note in column("SELECT payload FROM trash")?.into_iter().flatten() {
        known.extend(note.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| ids::is_valid_id(word)).map(str::to_owned));
    }
    Ok(known)
}

/// The files in the subfolders of a folder that spreads them by the first two digits of their id, which belong to none
/// of the known ones or were not finished.
fn strays(dir: &Path, known: &HashSet<String>) -> Vec<PathBuf> {
    let inside = |dir: &Path| fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path());
    let is_stray = |path: &PathBuf| {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else { return false };
        let id = name.split('.').next().unwrap_or_default();
        ids::is_valid_id(id) && (!known.contains(id) || name.ends_with(".part"))
    };
    inside(dir).filter(|dir| dir.is_dir()).flat_map(|dir| inside(&dir).collect::<Vec<_>>()).filter(|path| path.is_file() && is_stray(path)).collect()
}

/// Our own half-written copies among the files of Public. Their names are not allowed for anything else.
fn half_copies(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        // Links and junctions, which could point outside the library, are neither.
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            half_copies(&entry.path(), found);
        } else if kind.is_file() && is_partial(&entry.file_name().to_string_lossy()) {
            found.push(entry.path());
        }
    }
}

impl Library {
    /// Clears what cuts left in a zone, if that was not done yet. It waits for the next opening while files are being moved.
    pub(crate) fn clear_leftovers(&self, zone: ZoneKind) -> Result<()> {
        let pending = |conn: &Connection| {
            Ok(conn.query_row("SELECT EXISTS (SELECT 1 FROM chores WHERE name = 'leftovers') AND NOT EXISTS (SELECT 1 FROM transfers)", [], |r| r.get(0))?)
        };
        if !self.with_index(zone, pending)? {
            return Ok(());
        }
        let Ok(_turn) = self.transfers.try_lock() else { return Ok(()) };
        if !self.files_are_free() {
            return Ok(());
        }
        let _files = self.files_lock();
        let known = self.with_index(zone, known_ids)?;
        if zone == ZoneKind::Public {
            let mut readable = strays(&self.layout.index_dir().join("thumbs"), &known);
            half_copies(&self.layout.public_dir(), &mut readable);
            // They can be of a file that was on its way out of a protected zone, or into it.
            readable.iter().for_each(|path| drop(wipe_file(path)));
        } else {
            let dir = self.layout.zone_dir(&self.zone_dir_name(zone)?);
            for part in ["data", "thumbs"] {
                strays(&dir.join(part), &known).iter().for_each(|path| drop(fs::remove_file(path)));
            }
        }
        self.with_index(zone, |conn| Ok(conn.execute("DELETE FROM chores WHERE name = 'leftovers'", []).map(drop)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ImportMode;
    use crate::layout::Layout;
    use crate::sealer::testing::FakeSealer;
    use crate::zones::ZoneRegistry;
    use crate::{InProcessDecoder, PUBLIC_ROOT};

    const KEY: [u8; 32] = [3; 32];

    #[test]
    fn what_cuts_left_goes_once_and_nothing_else_does() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("lib");
        let open = || {
            let library = Library::open_with(&root, Box::new(InProcessDecoder)).unwrap();
            let layout = Layout::new(&root);
            let mut zones = ZoneRegistry::load(&layout).unwrap();
            if zones.find(ZoneKind::Private).is_none() {
                zones.add(&layout, ZoneKind::Private).unwrap();
            }
            library.open_zone(ZoneKind::Private, &KEY).unwrap();
            library
        };
        let library = open();
        let sealer = FakeSealer(Default::default());
        let files: Vec<PathBuf> = ["a.txt", "b.txt"].iter().map(|name| tmp.path().join(name)).collect();
        files.iter().for_each(|file| fs::write(file, "kept").unwrap());
        library.import(PUBLIC_ROOT, &files, ImportMode::Copy).unwrap();
        library.import_to_zone(ZoneKind::Private, "zone-private", &files, ImportMode::Copy, &sealer).unwrap();
        let ids = |zone| library.with_index(zone, |conn| Ok(known_ids(conn)?.into_iter().collect::<Vec<_>>())).unwrap();
        let (sealed, shown) = (ids(ZoneKind::Private), ids(ZoneKind::Public));
        // One is in the trash, and a restore that was cut had already put its file back.
        library.delete_zone_item(ZoneKind::Private, &sealed[0]).unwrap();
        let layout = &library.layout;
        let zone = library.zone_dir_name(ZoneKind::Private).unwrap();
        let entry: String = library.with_zone(ZoneKind::Private, |conn| Ok(conn.query_row("SELECT id FROM trash", [], |r| r.get(0))?)).unwrap();
        fs::rename(layout.zone_trash(&zone, &entry).join("data"), layout.zone_data(&zone, &sealed[0])).unwrap();

        let id = ids::new_id;
        let put = |path: PathBuf| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "x").unwrap();
            path
        };
        let left = || {
            [
                layout.zone_data(&zone, &id()),
                layout.zone_data(&zone, &sealed[1]).with_extension("part"),
                layout.zone_thumb(&zone, &id()),
                layout.public_dir().join("deep/.b.txt.part"),
                layout.thumb_path(&id()),
                layout.thumb_path(&id()).with_extension("audio"),
                layout.thumb_path(&shown[0]).with_extension(format!("{}.part", id())),
            ]
            .map(put)
        };
        let kept = [
            layout.zone_data(&zone, &sealed[0]),
            layout.zone_data(&zone, &sealed[1]),
            layout.public_dir().join("a.txt"),
            layout.public_dir().join("half.part"),
            layout.public_dir().join(".hidden"),
            layout.thumb_path(&shown[0]).with_extension("audio"),
            layout.zone_dir(&zone).join("data/00/readme.txt"),
        ];
        kept[3..].iter().cloned().for_each(|path| drop(put(path)));
        let left_by_a_cut = left();
        for zone in [ZoneKind::Public, ZoneKind::Private] {
            library.with_index(zone, |conn| Ok(conn.execute("INSERT INTO chores (name) VALUES ('leftovers')", [])?)).unwrap();
        }
        library.close_zone(ZoneKind::Private);

        drop(open());
        let there = |paths: &[PathBuf]| paths.iter().filter(|path| path.exists()).cloned().collect::<Vec<_>>();
        assert_eq!(there(&left_by_a_cut), Vec::<PathBuf>::new());
        assert_eq!(there(&kept), kept);

        // This version takes back its own cuts, so it is not done again.
        let later = left();
        drop(open());
        assert_eq!(there(&later), later);
    }
}
