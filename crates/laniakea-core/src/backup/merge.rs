//! Adding what a restored library holds to the one that is there (docs/backup.md). Nothing that is there is changed,
//! replaced or deleted, so stopping halfway loses nothing and doing it again goes on from there.
//!
//! Files are told apart by their content, never by their name alone. Each copy the backup has is first looked for in its
//! own folder and then anywhere else, in any zone: a file that was renamed or moved since then is not brought back, above
//! all not one that was moved out of Public to protect it. A different file with a name that is taken gets a number.
//!
//! A folder with a password of its own that is not in the library any more comes back whole, still locked, if there is a
//! file in it that the library does not have.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use super::Watch;
use crate::error::{Error, Result};
use crate::ids::{self, root_id};
use crate::import::{hash_file, move_file};
use crate::library::Library;
use crate::model::{VaultId, ZoneKind};
use crate::sealer::Sealer;
use crate::transfer::free_folder_name;
use crate::zonemove::{insert, meta};
use crate::zones::ZoneRegistry;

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
#[derive(Clone)]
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
    /// Folders with a password of their own that come whole, each with how many files.
    vaults: Vec<(VaultId, u64)>,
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

/// The outermost of the folders with a password around `zone` that `here` does not have open.
fn unknown_vault(here: &Library, other: &Library, zone: ZoneKind) -> Option<VaultId> {
    let unknown = |zone: &ZoneKind| if let ZoneKind::Vault(id) = zone { (!here.is_zone_open(*zone)).then_some(*id) } else { None };
    other.zones_around(zone).iter().rev().find_map(unknown)
}

impl Library {
    /// Public and every protected zone that is open, folders with a password of their own included. Not one of those
    /// whose zone is not open: nobody can say where it goes.
    fn reachable(&self) -> Vec<ZoneKind> {
        let placed = |zone: &ZoneKind| !matches!(self.zones_around(*zone).last(), Some(ZoneKind::Vault(_)));
        [ZoneKind::Public].into_iter().chain(self.open_kinds()).filter(placed).collect()
    }

    /// Whether a folder with a password of its own is locked, in what can be seen.
    fn has_locked_vault(&self) -> bool {
        let locked = |id: VaultId| !self.is_zone_open(ZoneKind::Vault(id));
        self.reachable().into_iter().any(|zone| self.vaults_under(zone, &root_id(zone)).into_iter().any(locked))
    }

    /// The files of every zone that is open, but for those whose content is not there.
    fn held(&self) -> Result<Vec<Held>> {
        let mut all = Vec::new();
        for zone in self.reachable() {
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
    /// count: this one must have open every zone the other has, and every
    /// folder with a password of its own, or what is in them would be taken for missing.
    pub fn plan_merge(&self, other: &Library) -> Result<MergePlan> {
        if [ZoneKind::Private, ZoneKind::Hidden].into_iter().any(|zone| other.is_zone_open(zone) && !self.is_zone_open(zone)) || self.has_locked_vault() {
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
        let come_whole: HashSet<VaultId> = missing(&here, backup.clone()).0.iter().filter_map(|f| unknown_vault(self, other, f.zone)).collect();
        let mut vaults = Vec::new();
        for id in come_whole {
            let before = backup.len();
            backup.retain(|file| unknown_vault(self, other, file.zone) != Some(id));
            vaults.push((id, (before - backup.len()) as u64));
        }
        let (add, same) = missing(&here, backup);
        let bytes = add.iter().map(|f| f.size).sum();
        Ok(MergePlan { add, vaults, same, bytes })
    }

    /// Does what [`Library::plan_merge`] worked out. Files of Public are moved out of `other`, which is of no use after
    /// this; those of a protected zone are opened with the key it had there (`from`) and sealed with the one it has here
    /// (`to`), a piece at a time. `rekey` makes the header at a path one that the master password of this library opens.
    pub fn merge(
        &self,
        other: &Library,
        plan: MergePlan,
        (from, to): (&dyn Sealer, &dyn Sealer),
        rekey: &dyn Fn(&Path) -> Result<()>,
        watch: &mut Watch,
    ) -> Result<Merged> {
        let mut done = Merged { same: plan.same, ..Default::default() };
        let mut tags: HashMap<ZoneKind, HashSet<String>> = HashMap::new();
        for zone in other.reachable().into_iter().filter(|zone| *zone == ZoneKind::Public || self.is_zone_open(*zone)) {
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
        for (id, files) in plan.vaults {
            watch(0)?;
            match self.adopt_vault(other, id, rekey) {
                Ok(()) => done.added += files,
                Err(_) => done.failed += files,
            }
        }
        for (zone, known) in &tags {
            self.adopt_tags(other, *zone, known)?;
            self.adopt_empty_folders(other, *zone)?;
        }
        self.unsettle();
        Ok(done)
    }

    /// Moves a folder with a password of its own here as it is, with any that is inside it. It fails if this library still
    /// has it, in its trash.
    fn adopt_vault(&self, other: &Library, id: VaultId, rekey: &dyn Fn(&Path) -> Result<()>) -> Result<()> {
        let home = other.vault_home(id).ok_or(Error::NotFound)?;
        let (path, name, flag) = other.with_index(home, |conn| {
            let sql = "SELECT parent_id, name, vault FROM folders WHERE id = ?1";
            let (parent, name, flag): (String, String, i64) = conn.query_row(sql, [id.to_string()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            Ok((Self::folder_names(conn, &parent)?, name, flag))
        })?;
        let theirs = ZoneRegistry::load(&other.layout)?;
        let coming = theirs.with_inner(&[id]);
        let dirs = |library: &Library, id: VaultId| library.layout.zone_dir(&id.to_string());
        if coming.iter().any(|id| dirs(self, *id).exists()) {
            return Err(Error::NameTaken);
        }
        other.close_zone(ZoneKind::Vault(id));
        coming.iter().try_for_each(|id| rekey(&other.layout.zone_header(&id.to_string())))?;
        let (home, parent) = self.folder_at(home, &path)?;
        let _files = self.files_lock();
        let mut ours = ZoneRegistry::load(&self.layout)?;
        // The list first, and the row that shows it last: cut in between, what is here is on the list.
        for inner in &coming {
            let within = if *inner != id {
                theirs.within(*inner)
            } else if let ZoneKind::Vault(outer) = home {
                Some(outer)
            } else {
                None
            };
            ours.adopt_vault(&self.layout, *inner, within)?;
            fs::rename(dirs(other, *inner), dirs(self, *inner))?;
        }
        self.with_index(home, |conn| {
            let dir = if home == ZoneKind::Public { Some(self.folder_dir(conn, &parent)?) } else { None };
            let name = free_folder_name(conn, &parent, &name, dir.as_deref())?;
            conn.execute("INSERT INTO folders (id, parent_id, name, vault) VALUES (?1, ?2, ?3, ?4)", params![id.to_string(), parent, name, flag])?;
            Ok(())
        })
    }

    /// The folder with those names, made if it is not there. One that has a password of its own by now leads into it, so
    /// the zone may be another.
    fn folder_at(&self, mut zone: ZoneKind, names: &[String]) -> Result<(ZoneKind, String)> {
        let mut at = root_id(zone);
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
            if self.zone_of_folder(&at) != zone {
                zone = self.zone_of_folder(&at);
            }
        }
        Ok((zone, at))
    }

    /// Brings one file over, with its title, dates, tags and marks. Answers with the name it got.
    fn adopt(&self, other: &Library, file: &Held, from: &dyn Sealer, to: &dyn Sealer) -> Result<String> {
        let (zone, folder) = self.folder_at(file.zone, &file.folders)?;
        match &file.path {
            Some(path) if zone == ZoneKind::Public => self.adopt_public(other, file, path, &folder),
            path => {
                let mut carried = other.with_index(file.zone, |conn| meta(conn, &file.id))?;
                if let Some(path) = path.as_ref().filter(|_| carried.hash.is_empty()) {
                    carried.hash = hash_file(path)?;
                }
                self.write_sealed(zone, &folder, &carried, &mut *other.open_item(file.zone, &file.id, from)?, to)
            }
        }
    }

    fn adopt_public(&self, other: &Library, file: &Held, path: &Path, folder: &str) -> Result<String> {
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
            carried.played.write(&conn, &id)?;
            return Ok(name);
        }
        insert(&conn, &ids::new_id(), folder, &name, &carried, None)?;
        Ok(name)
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
                "SELECT id FROM folders f WHERE parent_id IS NOT NULL AND vault = 0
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
            let mut list = ZoneRegistry::load(&layout).unwrap();
            if list.find(kind).is_none() {
                list.add(&layout, kind).unwrap();
            }
            library.open_zone(kind, &[key + kind.number(); 32]).unwrap();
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
        let folder = library.folder_at(zone, &folder.iter().map(|f| f.to_string()).collect::<Vec<_>>()).unwrap().1;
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
        here.merge(other, plan, (&sealer(0), &sealer(100)), &|_| Ok(()), &mut |_| Ok(())).unwrap()
    }

    #[test]
    fn what_is_missing_is_added_what_is_equal_is_ignored_and_what_differs_is_kept_twice() {
        let tmp = tempfile::tempdir().unwrap();
        let (here, other) = (library(&tmp.path().join("here"), 1), library(&tmp.path().join("other"), 50));
        for zone in [ZoneKind::Public, ZoneKind::Private, ZoneKind::Hidden] {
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

    /// Gives a folder of a library a password of its own, and answers with what it is now.
    fn protect(library: &Library, key: u8, folder: &str) -> ZoneKind {
        let id = library.begin_vault(folder, false, b"theirs").unwrap();
        let zone = ZoneKind::Vault(id);
        library.open_zone(zone, &[key.wrapping_add(zone.number()); 32]).unwrap();
        library.fill_vault(id, folder, false, &sealer(0), &mut |_, _| {}).unwrap();
        zone
    }

    /// A library with a folder with a password, which has another inside.
    fn with_vaults(root: &Path, zone: ZoneKind) -> (Library, [ZoneKind; 2]) {
        let other = library(root, 50);
        put(&other, zone, &["Trip"], "a.txt", "first");
        put(&other, zone, &["Trip", "Day"], "b.txt", "second");
        let find =
            |name: &str| other.with_index(zone, |c| Ok(c.query_row("SELECT id FROM folders WHERE name = ?1", [name], |r| r.get::<_, String>(0))?)).unwrap();
        let inner = protect(&other, 50, &find("Day"));
        let outer = protect(&other, 50, &find("Trip"));
        (other, [outer, inner])
    }

    #[test]
    fn a_folder_with_a_password_that_is_gone_comes_back_whole_and_locked() {
        for zone in [ZoneKind::Public, ZoneKind::Private, ZoneKind::Hidden] {
            let tmp = tempfile::tempdir().unwrap();
            let here = library(&tmp.path().join("here"), 1);
            let (other, vaults) = with_vaults(&tmp.path().join("other"), zone);
            let plan = here.plan_merge(&other).unwrap();
            let rekey = |header: &Path| Ok(fs::write(header, b"ours")?);
            let done = here.merge(&other, plan, (&sealer(0), &sealer(100)), &rekey, &mut |_| Ok(())).unwrap();
            assert_eq!(done, Merged { added: 2, ..Default::default() });
            for vault in vaults {
                assert!(!here.is_zone_open(vault));
                assert_eq!(fs::read(here.layout.zone_header(&here.zone_dir_name(vault).unwrap())).unwrap(), b"ours");
            }
            // While it is locked nobody can tell what it holds.
            assert!(matches!(here.plan_merge(&other), Err(Error::Locked)));
            for vault in vaults {
                here.open_zone(vault, &[50u8.wrapping_add(vault.number()); 32]).unwrap();
                assert_eq!(here.shown_zone(vault), zone);
            }
            assert_eq!(files(&here).len(), 2);
            let ZoneKind::Vault(outer) = vaults[0] else { unreachable!() };
            assert_eq!(ZoneRegistry::load(&here.layout).unwrap().with_inner(&[outer]).len(), 2);
        }
    }

    #[test]
    fn a_folder_that_got_a_password_since_the_backup_is_not_added_again_without_it() {
        let tmp = tempfile::tempdir().unwrap();
        let (here, _) = with_vaults(&tmp.path().join("here"), ZoneKind::Public);
        let other = library(&tmp.path().join("other"), 50);
        put(&other, ZoneKind::Public, &["Trip"], "a.txt", "first");
        put(&other, ZoneKind::Public, &["Trip", "Day"], "b.txt", "second");
        put(&other, ZoneKind::Public, &["Trip", "Day"], "c.txt", "third");
        assert_eq!(merge(&here, &other), Merged { added: 1, same: 2, ..Default::default() });
        assert_eq!(files(&here).len(), 3);
        // The one that was missing went where its folder is now, sealed.
        assert!(!here.root().join("Public/Trip").exists());
    }

    #[test]
    fn a_folder_that_has_a_password_in_both_gets_what_it_lacks() {
        let tmp = tempfile::tempdir().unwrap();
        let (here, vaults) = with_vaults(&tmp.path().join("here"), ZoneKind::Private);
        let (from, to) = (here.root().to_owned(), tmp.path().join("other"));
        drop(here);
        copy_tree(&from, &to);
        let open = |root: &Path| {
            let library = library(root, 50);
            vaults.iter().for_each(|vault| library.open_zone(*vault, &[50u8.wrapping_add(vault.number()); 32]).unwrap());
            library
        };
        let (here, other) = (open(&from), open(&to));
        let source = tmp.path().join("more.txt");
        fs::write(&source, "more").unwrap();
        other.import_to_zone(vaults[1], &root_id(vaults[1]), &[&source], ImportMode::Move, &sealer(9)).unwrap();
        assert_eq!(merge(&here, &other), Merged { added: 1, same: 2, ..Default::default() });
        assert_eq!(here.with_index(vaults[1], |c| Ok(c.query_row("SELECT COUNT(*) FROM items", [], |r| r.get::<_, i64>(0))?)).unwrap(), 2);
    }

    fn copy_tree(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap().flatten() {
            let to = to.join(entry.file_name());
            if entry.path().is_dir() { copy_tree(&entry.path(), &to) } else { fs::write(&to, fs::read(entry.path()).unwrap()).unwrap() }
        }
    }
}
