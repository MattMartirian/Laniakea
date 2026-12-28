//! Adding what a restored library holds to the one that is there (docs/backup.md). Nothing that is there is changed,
//! replaced or deleted, so stopping halfway loses nothing and doing it again goes on from there.
//!
//! Files are told apart by their content, never by their name alone. Each copy the backup has is first looked for in its
//! own folder and then anywhere else, in any zone: a file that was renamed or moved since then is not brought back, above
//! all not one that was moved out of Public to protect it. A different file with a name that is taken gets a number.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use super::Watch;
use crate::error::{Error, Result};
use crate::ids::{self, root_of};
use crate::import::{hash_file, move_file};
use crate::library::Library;
use crate::model::ZoneKind;
use crate::sealer::Sealer;
use crate::zonemove::{insert, meta};

const ZONES: [ZoneKind; 3] = [ZoneKind::Public, ZoneKind::Private, ZoneKind::Hidden];

/// What a merge did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Merged {
    /// Files that were not in the library.
    pub added: u64,
    /// Of those, how many got a number because another file had their name.
    pub renamed: u64,
    /// Files that were already there, and were left alone.
    pub same: u64,
    /// Files that could not be added. They are still in the backup.
    pub failed: u64,
}

/// A file one of the two libraries has.
struct Held {
    id: String,
    zone: ZoneKind,
    /// The names of its folders, from the zone down.
    folders: Vec<String>,
    name: String,
    size: u64,
    hash: String,
    /// Where it is, in Public. The others are sealed and always have their hash.
    path: Option<PathBuf>,
}

impl Held {
    /// Two folders whose names differ only by case are the same one.
    fn place(&self) -> (ZoneKind, String) {
        (self.zone, self.folders.join("/").to_lowercase())
    }
}

/// What a merge has to do, worked out before changing anything.
pub struct MergePlan {
    add: Vec<Held>,
    same: u64,
    pub bytes: u64,
}

/// Fills in the hashes a scan left for later, but only of files that may be equal to one of the others.
fn complete(files: &mut [Held], sizes: &HashSet<u64>) -> Result<()> {
    for file in files.iter_mut().filter(|f| f.hash.is_empty() && sizes.contains(&f.size)) {
        if let Some(path) = &file.path {
            file.hash = hash_file(path)?;
        }
    }
    Ok(())
}

/// The copies in `backup` that `here` has no copy for, and how many it has.
fn missing(here: &[Held], backup: Vec<Held>) -> (Vec<Held>, u64) {
    let mut free: HashMap<&str, Vec<(ZoneKind, String)>> = HashMap::new();
    for file in here.iter().filter(|f| !f.hash.is_empty()) {
        free.entry(&file.hash).or_default().push(file.place());
    }
    let total = backup.len();
    let mut take = |file: &Held, anywhere: bool| {
        let Some(places) = free.get_mut(file.hash.as_str()) else { return false };
        let found = if anywhere { places.len().checked_sub(1) } else { places.iter().position(|p| *p == file.place()) };
        found.map(|at| places.swap_remove(at)).is_some()
    };
    // Every copy that is still in its folder first, so that one is not taken for another that moved.
    let moved: Vec<Held> = backup.into_iter().filter(|file| !take(file, false)).collect();
    let add: Vec<Held> = moved.into_iter().filter(|file| !take(file, true)).collect();
    let same = (total - add.len()) as u64;
    (add, same)
}

impl Library {
    /// The files of every zone that is open, but for those whose content is not there.
    fn held(&self) -> Result<Vec<Held>> {
        let mut all = Vec::new();
        for zone in ZONES.into_iter().filter(|z| *z == ZoneKind::Public || self.is_zone_open(*z)) {
            let sealed = if zone == ZoneKind::Public { None } else { Some(self.zone_dir_name(zone)?) };
            self.with_index(zone, |conn| {
                let mut folders: HashMap<String, Vec<String>> = HashMap::new();
                let mut stmt = conn.prepare("SELECT id, folder_id, file_name, size, hash FROM items ORDER BY added, id")?;
                let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
                for row in rows {
                    let (id, folder, name, size, hash): (String, String, String, i64, String) = row?;
                    if !folders.contains_key(&folder) {
                        folders.insert(folder.clone(), Self::folder_names(conn, &folder)?);
                    }
                    let names = folders[&folder].clone();
                    let path = match &sealed {
                        Some(dir) => self.layout.zone_data(dir, &id),
                        None => names.iter().fold(self.layout.public_dir(), |dir, name| dir.join(name)).join(&name),
                    };
                    if path.is_file() {
                        all.push(Held { id, zone, folders: names, name, size: size.max(0) as u64, hash, path: sealed.is_none().then_some(path) });
                    }
                }
                Ok(())
            })?;
        }
        Ok(all)
    }

    /// Compares this library with another, usually one just restored from a backup. Of both, only the zones that are open
    /// count: this one must have open every zone the other has, or what is in them would be taken for missing.
    pub fn plan_merge(&self, other: &Library) -> Result<MergePlan> {
        if ZONES.into_iter().any(|zone| other.is_zone_open(zone) && !self.is_zone_open(zone)) {
            return Err(Error::Locked);
        }
        // What was changed from the Explorer counts as it is now.
        other.scan()?;
        self.scan()?;
        let (mut here, mut backup) = (self.held()?, other.held()?);
        let sizes = |files: &[Held]| files.iter().map(|f| f.size).collect::<HashSet<u64>>();
        let (ours, theirs) = (sizes(&here), sizes(&backup));
        complete(&mut here, &theirs)?;
        complete(&mut backup, &ours)?;
        let (add, same) = missing(&here, backup);
        let bytes = add.iter().map(|f| f.size).sum();
        Ok(MergePlan { add, same, bytes })
    }

    /// Does what [`Library::plan_merge`] worked out. Files of Public are moved out of `other`, which is of no use after
    /// this; those of a protected zone are opened with the key it had there (`from`) and sealed with the one it has here
    /// (`to`), in memory.
    pub fn merge(&self, other: &Library, plan: MergePlan, from: &dyn Sealer, to: &dyn Sealer, watch: &mut Watch) -> Result<Merged> {
        let mut done = Merged { same: plan.same, ..Default::default() };
        let mut tags: HashMap<ZoneKind, HashSet<String>> = HashMap::new();
        for zone in ZONES.into_iter().filter(|z| *z == ZoneKind::Public || other.is_zone_open(*z)) {
            tags.insert(zone, self.with_index(zone, tag_names)?);
        }
        for file in &plan.add {
            watch(0)?;
            match self.adopt(other, file, from, to) {
                Ok(name) => {
                    done.added += 1;
                    done.renamed += u64::from(name != file.name);
                }
                // Not about this file: the others would fail as well.
                Err(err @ (Error::Locked | Error::NoSpace | Error::Io(std::io::ErrorKind::StorageFull))) => return Err(err),
                Err(_) => done.failed += 1,
            }
            watch(file.size)?;
        }
        for (zone, known) in &tags {
            self.adopt_tags(other, *zone, known)?;
            self.adopt_empty_folders(other, *zone)?;
        }
        self.unsettle();
        Ok(done)
    }

    /// The folder with those names, made if it is not there.
    fn folder_at(&self, zone: ZoneKind, names: &[String]) -> Result<String> {
        let mut at = root_of(zone).to_owned();
        for name in names {
            let found = self.with_index(zone, |conn| {
                let sql = "SELECT id FROM folders WHERE parent_id = ?1 AND name = ?2 COLLATE NOCASE";
                Ok(conn.query_row(sql, params![at, name], |r| r.get::<_, String>(0)).optional()?)
            })?;
            at = match found {
                Some(id) => id,
                None if zone == ZoneKind::Public => self.create_folder(&at, name)?,
                None => self.create_zone_folder(zone, &at, name)?,
            };
        }
        Ok(at)
    }

    /// Brings one file over, with its title, dates, tags and marks. Answers with the name it got.
    fn adopt(&self, other: &Library, file: &Held, from: &dyn Sealer, to: &dyn Sealer) -> Result<String> {
        let folder = self.folder_at(file.zone, &file.folders)?;
        let (id, name) = match &file.path {
            Some(path) => self.adopt_public(other, file, path, &folder)?,
            None => {
                let mut carried = other.with_index(file.zone, |conn| meta(conn, &file.id))?;
                carried.plain = other.open_zone_item(file.zone, &file.id, from)?;
                let (id, _) = self.write_carried(file.zone, &folder, &carried, to)?;
                let name = self.with_index(file.zone, |conn| Ok(conn.query_row("SELECT file_name FROM items WHERE id = ?1", [&id], |r| r.get(0))?))?;
                (id, name)
            }
        };
        let played = other.with_index(file.zone, |conn| Played::read(conn, &file.id))?;
        self.with_index(file.zone, |conn| played.write(conn, &id))?;
        Ok(name)
    }

    fn adopt_public(&self, other: &Library, file: &Held, path: &std::path::Path, folder: &str) -> Result<(String, String)> {
        let mut carried = other.with_index(ZoneKind::Public, |conn| meta(conn, &file.id))?;
        let _files = self.files_lock();
        let conn = self.db();
        let dir = self.folder_dir(&conn, folder)?;
        fs::create_dir_all(&dir)?;
        // An item whose file was lost gets it back, instead of a second one beside it.
        let lost: Option<(String, String)> = conn
            .query_row(
                "SELECT id, file_name FROM items WHERE folder_id = ?1 AND file_name = ?2 COLLATE NOCASE AND missing = 1",
                params![folder, file.name],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .filter(|(_, name)| !dir.join(name).exists());
        let name = match &lost {
            Some((_, name)) => name.clone(),
            None => Self::free_file_name(&conn, folder, &dir, &file.name)?,
        };
        let dest = dir.join(&name);
        // From here until its row is in, a cut leaves a whole file that the next scan finds.
        carried.hash = move_file(path, &dest)?;
        if let Some((id, name)) = lost {
            let sql = "UPDATE items SET missing = 0, size = ?1, modified = ?2, hash = ?3 WHERE id = ?4";
            conn.execute(sql, params![carried.size, carried.modified, carried.hash, id])?;
            return Ok((id, name));
        }
        let id = ids::new_id();
        insert(&conn, &id, folder, &name, &carried, None)?;
        Ok((id, name))
    }

    /// A tag that is new here keeps the colour it had, and one kept on purpose comes even without files.
    fn adopt_tags(&self, other: &Library, zone: ZoneKind, known: &HashSet<String>) -> Result<()> {
        let theirs: Vec<(String, Option<String>, bool)> = other.with_index(zone, |conn| {
            let mut stmt = conn.prepare("SELECT name, color, kept FROM tags")?;
            Ok(stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?)
        })?;
        self.with_index(zone, |conn| {
            for (name, color, kept) in theirs.iter().filter(|(name, ..)| !known.contains(&name.to_lowercase())) {
                if *kept {
                    crate::tags::tag_id(conn, name, true)?;
                }
                match Self::set_tag_color_in(conn, name, color.as_deref()) {
                    // It came with no file and was not kept, so it is not here.
                    Ok(()) | Err(Error::NotFound) => {}
                    Err(err) => return Err(err),
                }
            }
            Ok(())
        })
    }

    /// Folders that were empty in the backup. The others are made when a file needs them, so one that was renamed since
    /// then does not come back with nothing in it.
    fn adopt_empty_folders(&self, other: &Library, zone: ZoneKind) -> Result<()> {
        let empty: Vec<Vec<String>> = other.with_index(zone, |conn| {
            let mut stmt = conn.prepare(
                "SELECT id FROM folders f WHERE parent_id IS NOT NULL
                 AND NOT EXISTS (SELECT 1 FROM items WHERE folder_id = f.id) AND NOT EXISTS (SELECT 1 FROM folders WHERE parent_id = f.id)",
            )?;
            let ids = stmt.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            ids.iter().map(|id| Self::folder_names(conn, id)).collect()
        })?;
        empty.iter().try_for_each(|names| self.folder_at(zone, names).map(drop))
    }
}

fn tag_names(conn: &Connection) -> Result<HashSet<String>> {
    let mut stmt = conn.prepare("SELECT name FROM tags")?;
    let names = stmt.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(names.into_iter().map(|name| name.to_lowercase()).collect())
}

/// What the player knows about a video or a song.
struct Played {
    duration: Option<i64>,
    marks: Vec<(i64, String)>,
    resume: Option<i64>,
    eq: Option<String>,
}

impl Played {
    fn read(conn: &Connection, id: &str) -> Result<Played> {
        let mut marks = conn.prepare("SELECT at_ms, name FROM marks WHERE item_id = ?1 ORDER BY id")?;
        Ok(Played {
            duration: conn.query_row("SELECT duration FROM items WHERE id = ?1", [id], |r| r.get(0))?,
            marks: marks.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?,
            resume: conn.query_row("SELECT at_ms FROM resume WHERE item_id = ?1", [id], |r| r.get(0)).optional()?,
            eq: conn.query_row("SELECT settings FROM eq WHERE item_id = ?1", [id], |r| r.get(0)).optional()?,
        })
    }

    /// Only adds: an item that got its lost file back keeps what it had.
    fn write(&self, conn: &Connection, id: &str) -> Result<()> {
        conn.execute("UPDATE items SET duration = COALESCE(duration, ?1) WHERE id = ?2", params![self.duration, id])?;
        for (at, name) in &self.marks {
            let sql = "INSERT INTO marks (item_id, at_ms, name) SELECT ?1, ?2, ?3 WHERE NOT EXISTS (SELECT 1 FROM marks WHERE item_id = ?1 AND at_ms = ?2)";
            conn.execute(sql, params![id, at, name])?;
        }
        if let Some(at) = self.resume {
            conn.execute("INSERT OR IGNORE INTO resume (item_id, at_ms) VALUES (?1, ?2)", params![id, at])?;
        }
        if let Some(settings) = &self.eq {
            conn.execute("INSERT OR IGNORE INTO eq (item_id, settings) VALUES (?1, ?2)", params![id, settings])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Mutex;

    use super::*;
    use crate::layout::Layout;
    use crate::model::ImportMode;
    use crate::sealer::testing::FakeSealer;
    use crate::zones::ZoneRegistry;

    const PROTECTED: [ZoneKind; 2] = [ZoneKind::Private, ZoneKind::Hidden];

    /// A library with both protected zones open, under keys of its own.
    fn library(root: &Path, key: u8) -> Library {
        let library = Library::open_with(root, Box::new(crate::InProcessDecoder)).unwrap();
        let layout = Layout::new(root);
        for kind in PROTECTED {
            ZoneRegistry::load(&layout).unwrap().add(&layout, kind).unwrap();
            library.open_zone(kind, &[key + kind as u8; 32]).unwrap();
        }
        library
    }

    fn sealer(first: u8) -> FakeSealer {
        FakeSealer(Mutex::new(first))
    }

    /// Puts a file with that content in a folder, which is made if needed, and answers with its id.
    fn put(library: &Library, zone: ZoneKind, folder: &[&str], name: &str, content: &str) -> String {
        let source = library.root().with_extension("source").join(name);
        fs::create_dir_all(source.parent().unwrap()).unwrap();
        fs::write(&source, content).unwrap();
        let folder = library.folder_at(zone, &folder.iter().map(|f| f.to_string()).collect::<Vec<_>>()).unwrap();
        let report = match zone {
            ZoneKind::Public => library.import(&folder, &[&source], ImportMode::Move).unwrap(),
            _ => library.import_to_zone(zone, &folder, &[&source], ImportMode::Move, &sealer(content.len() as u8)).unwrap(),
        };
        assert_eq!(report.imported, 1);
        library.with_index(zone, |c| Ok(c.query_row("SELECT id FROM items ORDER BY rowid DESC LIMIT 1", [], |r| r.get(0))?)).unwrap()
    }

    /// Every file as "zone/folders/name=content", sorted.
    fn files(library: &Library) -> Vec<String> {
        let content = |file: &Held| match &file.path {
            Some(path) => fs::read(path).unwrap(),
            None => library.open_zone_item(file.zone, &file.id, &sealer(0)).unwrap().to_vec(),
        };
        let line = |f: &Held| {
            let place = f.folders.iter().chain([&f.name]).fold(format!("{:?}", f.zone).to_lowercase(), |at, name| format!("{at}/{name}"));
            format!("{place}={}", String::from_utf8(content(f)).unwrap())
        };
        let mut all: Vec<String> = library.held().unwrap().iter().map(line).collect();
        all.sort();
        all
    }

    fn merge(here: &Library, other: &Library) -> Merged {
        let plan = here.plan_merge(other).unwrap();
        here.merge(other, plan, &sealer(0), &sealer(100), &mut |_| Ok(())).unwrap()
    }

    #[test]
    fn what_is_missing_is_added_what_is_equal_is_ignored_and_what_differs_is_kept_twice() {
        let tmp = tempfile::tempdir().unwrap();
        let (here, other) = (library(&tmp.path().join("here"), 1), library(&tmp.path().join("other"), 50));
        for zone in ZONES {
            put(&here, zone, &["Trips"], "same.txt", "same");
            put(&here, zone, &["Trips"], "both.txt", "new version");
            put(&here, zone, &[], "mine.txt", "only here");
            // Folder names are the same whatever their case.
            put(&other, zone, &["trips"], "same.txt", "same");
            put(&other, zone, &["trips"], "both.txt", "old version");
            put(&other, zone, &["trips", "Deep"], "more.txt", "only there");
        }
        assert_eq!(merge(&here, &other), Merged { added: 6, renamed: 3, same: 3, failed: 0 });
        let expected: Vec<String> = ["hidden", "private", "public"]
            .iter()
            .flat_map(|z| {
                ["Trips/Deep/more.txt=only there", "Trips/both (2).txt=old version", "Trips/both.txt=new version", "Trips/same.txt=same", "mine.txt=only here"]
                    .map(|f| format!("{z}/{f}"))
            })
            .collect();
        assert_eq!(files(&here), expected);
        // A second time there is nothing left to add.
        let again = library(&tmp.path().join("again"), 80);
        put(&again, ZoneKind::Hidden, &["Trips"], "both.txt", "old version");
        assert_eq!(merge(&here, &again), Merged { same: 1, ..Default::default() });
        assert_eq!(files(&here), expected);
    }

    #[test]
    fn a_file_that_moved_since_the_backup_does_not_come_back_least_of_all_to_public() {
        let tmp = tempfile::tempdir().unwrap();
        let (here, other) = (library(&tmp.path().join("here"), 1), library(&tmp.path().join("other"), 50));
        put(&here, ZoneKind::Hidden, &[], "renamed.txt", "secret");
        put(&here, ZoneKind::Public, &["New name"], "photo.txt", "photo");
        put(&other, ZoneKind::Public, &["Old name"], "secret.txt", "secret");
        put(&other, ZoneKind::Public, &["Old name"], "photo.txt", "photo");
        other.create_folder(crate::PUBLIC_ROOT, "Empty").unwrap();
        assert_eq!(merge(&here, &other), Merged { same: 2, ..Default::default() });
        assert_eq!(files(&here), ["hidden/renamed.txt=secret", "public/New name/photo.txt=photo"]);
        assert!(here.root().join("Public/Empty").is_dir() && !here.root().join("Public/Old name").exists());
    }

    #[test]
    fn there_are_never_fewer_copies_of_a_file_than_the_backup_had() {
        let tmp = tempfile::tempdir().unwrap();
        let (here, other) = (library(&tmp.path().join("here"), 1), library(&tmp.path().join("other"), 50));
        put(&here, ZoneKind::Public, &["B"], "x.txt", "x");
        for folder in ["A", "B", "C"] {
            put(&other, ZoneKind::Public, &[folder], "x.txt", "x");
        }
        assert_eq!(merge(&here, &other), Merged { added: 2, same: 1, ..Default::default() });
        assert_eq!(files(&here), ["public/A/x.txt=x", "public/B/x.txt=x", "public/C/x.txt=x"]);
    }

    #[test]
    fn a_file_changed_or_added_from_the_explorer_is_compared_by_what_it_is_now() {
        let tmp = tempfile::tempdir().unwrap();
        let (here, other) = (library(&tmp.path().join("here"), 1), library(&tmp.path().join("other"), 50));
        put(&here, ZoneKind::Public, &[], "edited.txt", "before");
        fs::write(here.root().join("Public/edited.txt"), "after!!").unwrap();
        fs::write(here.root().join("Public/dropped.txt"), "dropped").unwrap();
        put(&other, ZoneKind::Public, &[], "edited.txt", "before");
        put(&other, ZoneKind::Public, &[], "dropped.txt", "dropped");
        assert_eq!(merge(&here, &other), Merged { added: 1, renamed: 1, same: 1, failed: 0 });
        assert_eq!(files(&here), ["public/dropped.txt=dropped", "public/edited (2).txt=before", "public/edited.txt=after!!"]);
    }

    #[test]
    fn an_added_file_keeps_its_title_tags_colours_and_marks_and_a_lost_one_is_found_again() {
        let tmp = tempfile::tempdir().unwrap();
        let (here, other) = (library(&tmp.path().join("here"), 1), library(&tmp.path().join("other"), 50));
        let id = put(&other, ZoneKind::Public, &[], "song.txt", "la la");
        other.set_item_title(&id, "My song").unwrap();
        other.tag_items(std::slice::from_ref(&id), &["music".into(), "old".into()]).unwrap();
        other.set_tag_color("music", Some("#112233")).unwrap();
        other.set_tag_color("old", Some("#445566")).unwrap();
        other.with_index(ZoneKind::Public, |c| Ok(c.execute("INSERT INTO marks (item_id, at_ms, name) VALUES (?1, 7, 'here')", [&id])?)).unwrap();
        // This tag is known here, with another colour, and stays as it is.
        here.create_tag("old").unwrap();
        here.set_tag_color("old", Some("#000000")).unwrap();
        let lost = put(&here, ZoneKind::Public, &[], "lost.txt", "was here");
        fs::remove_file(here.root().join("Public/lost.txt")).unwrap();
        put(&other, ZoneKind::Public, &[], "lost.txt", "was here");

        assert_eq!(merge(&here, &other), Merged { added: 2, ..Default::default() });
        assert_eq!(files(&here), ["public/lost.txt=was here", "public/song.txt=la la"]);
        let rows = |sql: &str| here.with_index(ZoneKind::Public, |c| Ok(c.query_row(sql, [], |r| r.get::<_, String>(0))?)).unwrap();
        assert_eq!(rows("SELECT title || '/' || (SELECT name FROM marks WHERE item_id = items.id) FROM items WHERE file_name = 'song.txt'"), "My song/here");
        assert_eq!(rows("SELECT group_concat(name || color) FROM (SELECT name, color FROM tags ORDER BY name)"), "music#112233,old#000000");
        assert_eq!(rows("SELECT id FROM items WHERE file_name = 'lost.txt' AND missing = 0"), lost);
    }

    #[test]
    fn a_zone_that_is_closed_here_is_not_taken_for_an_empty_one() {
        let tmp = tempfile::tempdir().unwrap();
        let (here, other) = (library(&tmp.path().join("here"), 1), library(&tmp.path().join("other"), 50));
        here.close_zone(ZoneKind::Hidden);
        assert!(matches!(here.plan_merge(&other), Err(Error::Locked)));
    }
}
