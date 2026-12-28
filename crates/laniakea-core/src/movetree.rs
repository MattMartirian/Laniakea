//! Moving items and whole folders to a folder of any zone. What it takes is worked out first ([`Library::plan_move`]),
//! so its size and the files that cannot come are known before anything is touched.
//!
//! What changes zone goes together, as one transaction (`transfer.rs`): it makes a new item or folder and only then does
//! the old one go. What stays in its zone is a change in the index (and, in Public, a rename on the disk).

use std::collections::{HashMap, HashSet};
use std::fs;

use rusqlite::{Connection, params};

use crate::error::{Error, Result};
use crate::ids;
use crate::library::Library;
use crate::model::{VaultId, ZoneKind};
use crate::sealer::Sealer;
use crate::transfer::{Done, FolderSource, Incoming, NewFolder, Order, Origin, Place, Step, Stopped, check_access, free_folder_name, rename};
use crate::trash::subtree;
use crate::watch::{Told, Watch};
use crate::zonemove::{MoveReport, MovedFolder, MovedItem, meta};

/// What a move will do.
pub struct MovePlan {
    /// The part that changes zone. It also says where everything goes.
    order: Order,
    /// Loose items that stay in their zone, and those that change it. The latter are the first files of the order.
    near: Vec<MovedItem>,
    far: Vec<MovedItem>,
    near_folders: Vec<MovedFolder>,
    /// Folders that change zone, each with its place among those of the order.
    far_folders: Vec<(usize, MovedFolder)>,
    /// Bytes the files that change zone take until their originals go.
    size: u64,
}

impl MovePlan {
    /// Whether something changes zone, which copies files and takes its time. The rest is done at once.
    pub fn crosses(&self) -> bool {
        !self.order.files.is_empty() || !self.order.folders.is_empty()
    }

    /// What the move counts as it goes.
    pub fn total(&self) -> u64 {
        (self.order.files.len() + self.near.len() + self.near_folders.len()) as u64
    }

    /// Bytes the move takes on the library's drive while it runs: the originals go once all the copies are there.
    pub fn space_needed(&self) -> u64 {
        self.size
    }

    /// The least visible zone something goes to or comes from.
    pub fn most_private_zone(&self) -> ZoneKind {
        let sources = self.far.iter().map(|i| i.from_zone).chain(self.far_folders.iter().map(|(_, f)| f.from_zone));
        sources.fold(self.order.zone, |least, zone| if least.is_more_visible_than(zone) { zone } else { least })
    }
}

/// The tags of the files in some folders, each once.
fn tags_in(conn: &Connection, folders: &[String]) -> Result<Vec<String>> {
    let mut stmt =
        conn.prepare("SELECT DISTINCT t.name FROM items i JOIN item_tags it ON it.item_id = i.id JOIN tags t ON t.id = it.tag_id WHERE i.folder_id = ?1")?;
    let mut tags = Vec::new();
    let mut seen = HashSet::new();
    for folder in folders {
        for name in stmt.query_map([folder], |r| r.get::<_, String>(0))? {
            let name = name?;
            if seen.insert(name.to_lowercase()) {
                tags.push(name);
            }
        }
    }
    Ok(tags)
}

impl Library {
    /// Works out what moving items and folders (with everything in them) to `folder_id` takes. `open` lists the protected
    /// zones the caller may touch; what is in another one is skipped as if it did not exist. A folder cannot go into
    /// itself, and what is inside a folder that moves goes with it even if it was asked for as well.
    pub fn plan_move(&self, item_ids: &[String], folder_ids: &[String], folder_id: &str, open: &[ZoneKind]) -> Result<MovePlan> {
        let reachable = |zone: ZoneKind| zone == ZoneKind::Public || open.contains(&zone);
        let target = self.zone_of_folder(folder_id);
        if !reachable(target) {
            return Err(Error::NotFound);
        }
        self.with_index(target, |conn| Self::require_folder(conn, folder_id))?;
        self.refuse_file_vault(folder_id)?;

        let (item_ids, vaults) = self.part_file_vaults(item_ids.to_vec());
        let mut trees = Vec::new();
        for id in folder_ids.iter().chain(&vaults).filter(|id| ids::is_valid_id(id) && !ids::is_zone_root(id)) {
            let zone = self.zone_holding_folder(id);
            if reachable(zone) && self.with_index(zone, |conn| Self::require_folder(conn, id)).is_ok() {
                trees.push((zone, id.clone()));
            }
        }
        if trees.iter().any(|(zone, _)| *zone == ZoneKind::Public && target != ZoneKind::Public) {
            // What was added from the Explorer goes too: the folder disappears from there.
            self.scan()?;
        }
        let around = self.zones_around(target);
        let mut inside = HashSet::new();
        let mut roots = Vec::new();
        for (zone, id) in trees {
            let mut tree = self.with_index(zone, |conn| subtree(conn, &id))?;
            let holds_target = |folder: &String| folder == folder_id || VaultId::parse(folder).is_some_and(|own| around.contains(&ZoneKind::Vault(own)));
            if tree.iter().any(holds_target) {
                return Err(Error::InvalidRequest);
            }
            inside.extend(tree.drain(1..));
            roots.push((zone, id));
        }
        let mut seen = HashSet::new();
        roots.retain(|(_, id)| !inside.contains(id) && seen.insert(id.clone()));
        inside.extend(seen);

        let mut plan = MovePlan::to(target, folder_id);
        let mut asked = HashSet::new();
        for id in item_ids.iter().filter(|id| ids::is_valid_id(id) && asked.insert(*id)) {
            let zone = self.zone_of_item(id);
            if !reachable(zone) {
                continue;
            }
            let found = self.with_index(zone, |conn| {
                let folder: String = conn.query_row("SELECT folder_id FROM items WHERE id = ?1", [id], |r| r.get(0))?;
                Ok((folder, meta(conn, id)?))
            });
            let Ok((from_folder, row)) = found else { continue };
            if inside.contains(&from_folder) {
                continue;
            }
            let item = MovedItem { from: id.clone(), to: id.clone(), from_zone: zone, to_zone: target, from_folder, tags: row.tags, new_tags: Vec::new() };
            if zone == target {
                plan.near.push(item);
            } else {
                plan.size += plan.takes(zone, row.size);
                plan.order.files.push(Incoming { folder: None, origin: Origin::Item(zone, id.clone()) });
                plan.far.push(item);
            }
        }
        for (zone, id) in roots {
            self.with_index(zone, |conn| plan.add_folder(conn, zone, &id))?;
        }
        Ok(plan)
    }

    /// The names of the files that cannot leave their zone, as far as can be told without copying them.
    pub fn blocked_moves(&self, plan: &MovePlan) -> Vec<String> {
        let mut blocked = Vec::new();
        for file in &plan.order.files {
            let Origin::Item(ZoneKind::Public, id) = &file.origin else { continue };
            let path = self.item_path(&self.db(), id);
            if let Ok(path) = path
                && check_access(&path, true).is_err()
            {
                blocked.push(path.file_name().unwrap_or_default().to_string_lossy().into_owned());
            }
        }
        blocked
    }

    /// Carries out a plan. What changes zone goes whole, or not at all when a file cannot come and `leave_out` does not
    /// allow going on without it; then nothing else is moved either. `watch` is told how many files went and how many did
    /// not, as they are dealt with.
    pub fn move_plan(
        &self,
        mut plan: MovePlan,
        leave_out: bool,
        sealer: &dyn Sealer,
        watch: &mut dyn Watch<(u64, u64)>,
    ) -> std::result::Result<MoveReport, Stopped> {
        let mut report = MoveReport::default();
        if plan.crosses() {
            plan.order.leave_out = leave_out;
            self.move_far(&plan, sealer, watch, &mut report)?;
        } else {
            // It takes no time, so it is not stopped halfway.
            watch.settle()?;
        }
        for item in plan.near {
            let done = match plan.order.zone {
                ZoneKind::Public => self.move_items(std::slice::from_ref(&item.from), &plan.order.folder_id).map(|n| n > 0),
                zone => self.move_within_zone(zone, &item.from, &plan.order.folder_id),
            };
            match done {
                Ok(true) => report.moved.push(item),
                Ok(false) if item.from_folder == plan.order.folder_id => {}
                _ => report.refused += 1,
            }
            watch.step((1, 0));
        }
        for folder in plan.near_folders {
            match self.move_folder_within(plan.order.zone, &folder.from, &plan.order.folder_id) {
                Ok(true) => report.folders.push(folder),
                Ok(false) => {}
                Err(_) => report.refused += 1,
            }
            watch.step((1, 0));
        }
        self.unsettle();
        // Whoever asked knows a file with a password of its own as a file.
        for folder in std::mem::take(&mut report.folders) {
            match VaultId::parse(&folder.to).and_then(|id| self.file_vault(id)) {
                Some((_, row)) => report.moved.push(MovedItem {
                    from: folder.from,
                    to: folder.to,
                    from_zone: folder.from_zone,
                    to_zone: folder.to_zone,
                    from_folder: folder.from_folder,
                    // Those that are told outside. The others move locked.
                    tags: row.shown.tags.unwrap_or_default(),
                    new_tags: Vec::new(),
                }),
                None => report.folders.push(folder),
            }
        }
        Ok(report)
    }

    /// The part of a plan that changes zone.
    fn move_far(&self, plan: &MovePlan, sealer: &dyn Sealer, watch: &mut dyn Watch<(u64, u64)>, report: &mut MoveReport) -> std::result::Result<(), Stopped> {
        let mut known: HashSet<String> = self.with_index(plan.order.zone, |conn| {
            let mut stmt = conn.prepare("SELECT name FROM tags")?;
            Ok(stmt.query_map([], |r| r.get::<_, String>(0).map(|name| name.to_lowercase()))?.collect::<rusqlite::Result<_>>()?)
        })?;
        let colors = self.tag_colors(plan);
        let done = self.transfer_plan(plan, sealer, watch)?;
        report.kept = done.kept;
        report.refused = done.items.iter().filter(|to| to.is_none()).count() as u64;
        let mut arrive = |zone: ZoneKind, tags: &[String]| {
            let new: Vec<String> = tags.iter().filter(|tag| known.insert(tag.to_lowercase())).cloned().collect();
            for tag in &new {
                if let Some(color) = colors.get(&(zone, tag.clone())) {
                    let _ = self.with_index(plan.order.zone, |conn| Self::set_tag_color_in(conn, tag, color.as_deref()));
                }
            }
            new
        };
        for (item, to) in plan.far.iter().zip(&done.items) {
            let Some(to) = to else { continue };
            let new_tags = arrive(item.from_zone, &item.tags);
            report.moved.push(MovedItem { to: to.clone(), new_tags, ..item.clone() });
        }
        for (at, folder) in &plan.far_folders {
            let new_tags = arrive(folder.from_zone, &folder.tags);
            report.folders.push(MovedFolder { to: done.folders[*at].clone(), new_tags, ..folder.clone() });
        }
        Ok(())
    }

    /// Carries out the part of a plan that changes zone, and tells nothing about tags.
    pub(crate) fn transfer_plan(&self, plan: &MovePlan, sealer: &dyn Sealer, watch: &mut dyn Watch<(u64, u64)>) -> std::result::Result<Done, Stopped> {
        let how = |what| match what {
            Step::Ready => (1, 0),
            Step::LeftOut(_) => (0, 1),
        };
        self.transfer_all(&plan.order, sealer, &mut Told { to: watch, how })
    }

    /// The colours of the tags that change zone, by the zone they come from.
    fn tag_colors(&self, plan: &MovePlan) -> HashMap<(ZoneKind, String), Option<String>> {
        let mut colors = HashMap::new();
        let items = plan.far.iter().map(|i| (i.from_zone, &i.tags));
        for (zone, tags) in items.chain(plan.far_folders.iter().map(|(_, f)| (f.from_zone, &f.tags))) {
            for tag in tags {
                let read = || self.with_index(zone, |conn| Ok(conn.query_row("SELECT color FROM tags WHERE name = ?1 COLLATE NOCASE", [tag], |r| r.get(0))?));
                colors.entry((zone, tag.clone())).or_insert_with(|| read().ok().flatten());
            }
        }
        colors
    }

    /// Puts a folder, with everything in it, under another one of its zone. It gets a number if the name is taken there.
    /// Says whether it moved: one that was already there does not.
    fn move_folder_within(&self, zone: ZoneKind, id: &str, to: &str) -> Result<bool> {
        let _files = self.files_lock();
        self.with_index(zone, |conn| {
            Self::require_folder(conn, to)?;
            let sql = "SELECT parent_id, name, vault > 0 FROM folders WHERE id = ?1";
            let (parent, name, vault): (String, String, bool) = conn.query_row(sql, [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            if parent == to {
                return Ok(false);
            }
            let tree = subtree(conn, id)?;
            if tree.iter().any(|folder| folder == to) {
                return Err(Error::InvalidRequest);
            }
            let dir = if zone == ZoneKind::Public { Some(self.folder_dir(conn, to)?) } else { None };
            let name = free_folder_name(conn, to, &name, dir.as_deref())?;
            // One with a password of its own has no directory there.
            let dirs = if let (Some(dir), false) = (dir, vault) { Some((self.folder_dir(conn, id)?, dir.join(&name))) } else { None };
            if let Some((from, to)) = &dirs {
                fs::create_dir_all(to.parent().unwrap_or(to))?;
                rename(from, to)?;
            }
            let moved = (|| {
                let tx = conn.unchecked_transaction()?;
                tx.execute("UPDATE folders SET parent_id = ?1, name = ?2 WHERE id = ?3", params![to, name, id])?;
                forget_places(&tx, id)?;
                Ok(tx.commit()?)
            })();
            if let (Err(_), Some((from, to))) = (&moved, &dirs) {
                // Put the directory back so disk and index still agree.
                let _ = rename(to, from);
            }
            moved.map(|()| true)
        })
    }
}

/// What moved starts over in the order of every view above it. The views inside the folder keep theirs.
fn forget_places(conn: &Connection, folder: &str) -> Result<()> {
    const SUB: &str = "WITH RECURSIVE sub(id) AS (SELECT ?1 UNION ALL SELECT f.id FROM folders f JOIN sub ON f.parent_id = sub.id)";
    for (table, what) in
        [("view_order", "item_id IN (SELECT i.id FROM items i JOIN sub ON i.folder_id = sub.id)"), ("view_folder_order", "folder_id IN (SELECT id FROM sub)")]
    {
        conn.execute(&format!("{SUB} DELETE FROM {table} WHERE {what} AND view_id NOT IN (SELECT id FROM sub)"), [folder])?;
    }
    Ok(())
}

impl MovePlan {
    pub(crate) fn to(zone: ZoneKind, folder_id: &str) -> MovePlan {
        MovePlan {
            order: Order { zone, folder_id: folder_id.to_owned(), folders: Vec::new(), files: Vec::new(), moves: true, leave_out: false, only_id: None },
            near: Vec::new(),
            far: Vec::new(),
            near_folders: Vec::new(),
            far_folders: Vec::new(),
            size: 0,
        }
    }

    pub(crate) fn leave_out(&mut self, allowed: bool) {
        self.order.leave_out = allowed;
    }

    /// Adds a file on its own, to a vault made for it: `id` is that of both.
    pub(crate) fn add_only_file(&mut self, zone: ZoneKind, item: &str, size: i64, id: &str) {
        self.size += self.takes(zone, size);
        self.order.files.push(Incoming { folder: None, origin: Origin::Item(zone, item.to_owned()) });
        self.order.only_id = Some(id.to_owned());
    }

    /// Whether it is about a file, and not about a folder with what is in it: one that goes into its vault, or out of it.
    pub(crate) fn is_file(&self) -> bool {
        let from_file = |origin: &Origin| matches!(origin, Origin::Item(ZoneKind::Vault(own), id) if own.to_string() == *id);
        self.order.only_id.is_some() || (self.order.files.len() == 1 && from_file(&self.order.files[0].origin))
    }

    /// The room a file takes while it moves: none from one protected zone to another, where it goes as it is.
    fn takes(&self, from: ZoneKind, size: i64) -> u64 {
        if from == ZoneKind::Public || self.order.zone == ZoneKind::Public { size.max(0) as u64 } else { 0 }
    }

    /// Adds a folder to the plan, with everything under it when it changes zone.
    fn add_folder(&mut self, conn: &Connection, zone: ZoneKind, id: &str) -> Result<()> {
        let tree = subtree(conn, id)?;
        let from_folder: String = conn.query_row("SELECT parent_id FROM folders WHERE id = ?1", [id], |r| r.get(0))?;
        let moved = MovedFolder {
            from: id.to_owned(),
            to: id.to_owned(),
            from_zone: zone,
            to_zone: self.order.zone,
            from_folder,
            tags: if zone == self.order.zone { Vec::new() } else { tags_in(conn, &tree)? },
            new_tags: Vec::new(),
        };
        if zone == self.order.zone {
            self.near_folders.push(moved);
            return Ok(());
        }
        self.far_folders.push((self.order.folders.len(), moved));
        self.add_tree(conn, zone, tree, None)
    }

    /// Adds what is in a folder, and not the folder, which goes away: the one everything goes to takes its place.
    pub(crate) fn add_contents(&mut self, conn: &Connection, zone: ZoneKind, id: &str) -> Result<()> {
        self.add_tree(conn, zone, subtree(conn, id)?, Some(Place::Target))
    }

    /// Adds everything in the root folder of a zone, as a new folder called `name`.
    pub(crate) fn add_whole(&mut self, conn: &Connection, zone: ZoneKind, root: &str, name: &str) -> Result<()> {
        let at = self.order.folders.len();
        self.add_tree(conn, zone, subtree(conn, root)?, Some(Place::New))?;
        self.order.folders[at].name = name.to_owned();
        Ok(())
    }

    /// Adds folders, parents first, and the files in them. `top` says what the first one becomes when that is not what
    /// the index says of it.
    fn add_tree(&mut self, conn: &Connection, zone: ZoneKind, tree: Vec<String>, mut top: Option<Place>) -> Result<()> {
        let mut places: HashMap<String, usize> = HashMap::new();
        let mut items = conn.prepare("SELECT id, size FROM items WHERE folder_id = ?1")?;
        for folder in tree {
            let (parent, name, vault): (Option<String>, String, i64) =
                conn.query_row("SELECT parent_id, name, vault FROM folders WHERE id = ?1", [&folder], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            let own = VaultId::parse(&folder).filter(|_| vault > 0).map_or(Place::New, |id| Place::Vault(id, vault));
            let here = self.order.folders.len();
            let parent = parent.and_then(|parent| places.get(&parent).copied());
            self.order.folders.push(NewFolder { parent, name, place: top.take().unwrap_or(own), source: FolderSource::Zone(zone, folder.clone()) });
            for item in items.query_map([&folder], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
                let (item, size) = item?;
                self.size += self.takes(zone, size);
                self.order.files.push(Incoming { folder: Some(here), origin: Origin::Item(zone, item) });
            }
            places.insert(folder, here);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Mutex;

    use super::*;
    use crate::ids::{PUBLIC_ROOT, root_of};
    use crate::model::{FolderNode, ImportMode};
    use crate::sealer::testing::FakeSealer;
    use crate::transfer::CutTransfer;
    use crate::zones::ZoneRegistry;

    const ZONES: [ZoneKind; 3] = [ZoneKind::Public, ZoneKind::Private, ZoneKind::Hidden];
    const OPEN: [ZoneKind; 2] = [ZoneKind::Private, ZoneKind::Hidden];
    const TREE: [&str; 6] =
        ["canary-trip", "canary-trip/a.txt=first", "canary-trip/day", "canary-trip/day/b.txt=second", "canary-trip/day/raw", "canary-trip/empty"];

    struct Bench {
        dir: tempfile::TempDir,
        library: Library,
        sealer: FakeSealer,
    }

    impl Bench {
        /// A library with its zones open and in Public a folder `canary-trip` with files in it and under it.
        fn new() -> Bench {
            let dir = tempfile::tempdir().unwrap();
            let library = open(dir.path());
            for zone in OPEN {
                ZoneRegistry::load(&library.layout).unwrap().add(&library.layout, zone).unwrap();
                library.open_zone(zone, &[zone.number() + 1; 32]).unwrap();
            }
            let trip = dir.path().join("canary-trip");
            for folder in ["day/raw", "empty"] {
                fs::create_dir_all(trip.join(folder)).unwrap();
            }
            fs::write(trip.join("a.txt"), "first").unwrap();
            fs::write(trip.join("day/b.txt"), "second").unwrap();
            let bench = Bench { dir, library, sealer: FakeSealer(Mutex::new(0)) };
            let plan = bench.library.plan_import(&[trip]);
            bench.library.import_plan(PUBLIC_ROOT, plan, ImportMode::Move, false, &bench.sealer, &mut |_| {}).unwrap();
            bench
        }

        fn public(&self) -> std::path::PathBuf {
            self.library.layout.public_dir()
        }

        fn folder(&self, zone: ZoneKind, name: &str) -> String {
            self.library.with_index(zone, |c| Ok(c.query_row("SELECT id FROM folders WHERE name = ?1", [name], |r| r.get(0))?)).unwrap()
        }

        fn item(&self, zone: ZoneKind, name: &str) -> String {
            self.library.with_index(zone, |c| Ok(c.query_row("SELECT id FROM items WHERE file_name = ?1", [name], |r| r.get(0))?)).unwrap()
        }

        fn go(&self, items: &[String], folders: &[String], to: &str) -> std::result::Result<MoveReport, Stopped> {
            let plan = self.library.plan_move(items, folders, to, &OPEN)?;
            let total = plan.total();
            let mut seen = 0;
            let done = self.library.move_plan(plan, false, &self.sealer, &mut |(ok, not)| seen += ok + not)?;
            assert_eq!(seen, total, "everything is accounted for");
            Ok(done)
        }

        /// Every folder and file (`path=content`) of a zone, sorted.
        fn held(&self, zone: ZoneKind) -> Vec<String> {
            let root = self.library.zone_tree(zone).unwrap_or_else(|_| self.library.tree().unwrap().remove(0));
            let mut out = Vec::new();
            self.walk(zone, &root, "", &mut out);
            out.sort();
            out
        }

        fn walk(&self, zone: ZoneKind, node: &FolderNode, path: &str, out: &mut Vec<String>) {
            let items: Vec<(String, String)> = self
                .library
                .with_index(zone, |c| {
                    let mut stmt = c.prepare("SELECT id, file_name FROM items WHERE folder_id = ?1")?;
                    Ok(stmt.query_map([&node.id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
                })
                .unwrap();
            for (id, name) in items {
                let bytes = match zone {
                    ZoneKind::Public => fs::read(self.library.item_path(&self.library.db(), &id).unwrap()).unwrap(),
                    _ => self.library.open_zone_item(zone, &id, &self.sealer).unwrap().to_vec(),
                };
                out.push(format!("{path}{name}={}", String::from_utf8(bytes).unwrap()));
            }
            for child in &node.children {
                out.push(format!("{path}{}", child.name));
                self.walk(zone, child, &format!("{path}{}/", child.name), out);
            }
        }

        fn assert_not_named(&self, canary: &str) {
            let mut stack = vec![self.dir.path().join("library")];
            while let Some(folder) = stack.pop() {
                for entry in fs::read_dir(folder).unwrap() {
                    let path = entry.unwrap().path();
                    assert!(!path.to_string_lossy().contains(canary), "{}", path.display());
                    if path.is_dir() {
                        stack.push(path);
                    } else {
                        let bytes = fs::read(&path).unwrap();
                        assert!(!bytes.windows(canary.len()).any(|w| w == canary.as_bytes()), "named in {}", path.display());
                    }
                }
            }
        }
    }

    fn open(dir: &Path) -> Library {
        Library::open_with(&dir.join("library"), Box::new(crate::InProcessDecoder)).unwrap()
    }

    #[test]
    fn a_folder_goes_through_every_zone_whole_and_leaves_nothing_behind() {
        let bench = Bench::new();
        bench.library.tag_items(&[bench.item(ZoneKind::Public, "b.txt")], &["canary-tag".into()]).unwrap();
        bench.library.set_tag_color("canary-tag", Some("#123456")).unwrap();
        fs::write(bench.public().join("canary-trip/day/Thumbs.db"), "small pictures").unwrap();
        let mut id = bench.folder(ZoneKind::Public, "canary-trip");
        let mut from = ZoneKind::Public;
        for to in [ZoneKind::Private, ZoneKind::Hidden, ZoneKind::Public] {
            let report = bench.go(&[], std::slice::from_ref(&id), root_of(to)).unwrap();
            assert_eq!((report.folders.len(), report.moved.len(), report.refused, report.kept), (1, 0, 0, 0));
            let moved = &report.folders[0];
            assert_eq!((moved.from_zone, moved.to_zone, moved.from_folder.as_str()), (from, to, root_of(from)));
            assert_eq!((moved.tags.clone(), moved.new_tags.clone()), (vec!["canary-tag".to_owned()], vec!["canary-tag".to_owned()]));
            assert_eq!(bench.held(to), TREE, "{to:?}");
            for other in ZONES.into_iter().filter(|zone| *zone != to) {
                assert!(bench.held(other).is_empty(), "{other:?} still has something");
            }
            if to != ZoneKind::Public {
                assert!(fs::read_dir(bench.public()).unwrap().next().is_none());
                bench.assert_not_named("canary-t");
            }
            let color: Option<String> = bench.library.with_index(to, |c| Ok(c.query_row("SELECT color FROM tags", [], |r| r.get(0))?)).unwrap();
            assert_eq!(color.as_deref(), Some("#123456"));
            (id, from) = (moved.to.clone(), to);
        }
        assert_eq!(fs::read(bench.public().join("canary-trip/day/b.txt")).unwrap(), b"second");
        assert_eq!(bench.library.scan().unwrap().items_added, 0);
    }

    #[test]
    fn a_folder_moves_inside_its_zone_without_becoming_another_one() {
        for zone in ZONES {
            let bench = Bench::new();
            let root = root_of(zone);
            let mut trip = bench.folder(ZoneKind::Public, "canary-trip");
            if zone != ZoneKind::Public {
                trip = bench.go(&[], &[trip], root).unwrap().folders[0].to.clone();
            }
            let day = bench.folder(zone, "day");
            let report = bench.go(&[], std::slice::from_ref(&day), root).unwrap();
            assert_eq!((report.folders[0].to.as_str(), report.refused), (day.as_str(), 0));
            assert!(bench.held(zone).contains(&"day/b.txt=second".to_owned()));
            // Into itself or into what it holds it cannot go, and where it already is it stays.
            for inside in [day.clone(), bench.folder(zone, "raw")] {
                assert!(matches!(bench.go(&[], std::slice::from_ref(&day), &inside).unwrap_err().error, Error::InvalidRequest));
            }
            assert!(bench.go(&[], std::slice::from_ref(&day), root).unwrap().folders.is_empty());
            // One with that name is there already: they do not mix.
            match zone {
                ZoneKind::Public => bench.library.create_folder(&trip, "DAY").unwrap(),
                _ => bench.library.create_zone_folder(zone, &trip, "DAY").unwrap(),
            };
            bench.go(&[], &[day], &trip).unwrap();
            assert!(bench.held(zone).contains(&"canary-trip/day (2)/b.txt=second".to_owned()), "{:?}", bench.held(zone));
            assert_eq!(bench.library.scan().unwrap().folders_added, 0);
        }
    }

    #[test]
    fn what_is_inside_a_folder_that_moves_goes_once_even_if_it_was_picked_too() {
        let bench = Bench::new();
        let folders = [bench.folder(ZoneKind::Public, "day"), bench.folder(ZoneKind::Public, "canary-trip")];
        let items = [bench.item(ZoneKind::Public, "b.txt")];
        let report = bench.go(&items, &folders, root_of(ZoneKind::Private)).unwrap();
        assert_eq!((report.folders.len(), report.moved.len()), (1, 0));
        assert_eq!(bench.held(ZoneKind::Private), TREE);
    }

    #[test]
    fn a_file_that_cannot_come_keeps_the_whole_folder_where_it_was_unless_it_is_left_out() {
        let bench = Bench::new();
        // The index says there is a file, and there is none on the disk.
        fs::remove_file(bench.public().join("canary-trip/day/b.txt")).unwrap();
        let trip = bench.folder(ZoneKind::Public, "canary-trip");
        let private = root_of(ZoneKind::Private);
        let stopped = bench.go(&[], std::slice::from_ref(&trip), private).unwrap_err();
        assert_eq!(stopped.file.as_deref(), Some("b.txt"));
        assert!(bench.held(ZoneKind::Private).is_empty() && bench.public().join("canary-trip/a.txt").exists());

        let plan = bench.library.plan_move(&[], &[trip], private, &OPEN).unwrap();
        assert_eq!((plan.crosses(), plan.space_needed(), plan.most_private_zone()), (true, 11, ZoneKind::Private));
        assert_eq!(bench.library.blocked_moves(&plan), ["b.txt"]);
        let report = bench.library.move_plan(plan, true, &bench.sealer, &mut |_| {}).unwrap();
        assert_eq!((report.folders.len(), report.refused), (1, 1));
        assert!(bench.held(ZoneKind::Private).contains(&"canary-trip/a.txt=first".to_owned()));
        assert!(bench.public().join("canary-trip/day").exists() && !bench.public().join("canary-trip/empty").exists());
    }

    #[test]
    fn a_folder_of_a_closed_zone_does_not_exist() {
        let bench = Bench::new();
        let trip = bench.go(&[], &[bench.folder(ZoneKind::Public, "canary-trip")], root_of(ZoneKind::Hidden)).unwrap().folders[0].to.clone();
        let plan = bench.library.plan_move(&[], std::slice::from_ref(&trip), PUBLIC_ROOT, &[ZoneKind::Private]).unwrap();
        assert_eq!(plan.total(), 0);
        assert!(matches!(bench.library.plan_move(&[], &[], &trip, &[]), Err(Error::NotFound)));
    }

    #[test]
    fn a_move_cut_after_its_copies_arrived_waits_for_the_zone_it_came_from_to_finish() {
        let bench = Bench::new();
        let private = root_of(ZoneKind::Private);
        let trip = bench.go(&[], &[bench.folder(ZoneKind::Public, "canary-trip")], private).unwrap().folders[0].to.clone();
        let plan = bench.library.plan_move(&[], &[trip], PUBLIC_ROOT, &OPEN).unwrap();
        bench.library.cut_after_commit(&plan.order, &bench.sealer);
        let Bench { dir, library, sealer } = bench;
        drop(library);

        let bench = Bench { library: open(dir.path()), dir, sealer };
        assert_eq!(bench.held(ZoneKind::Public), TREE);
        bench.library.open_zone(ZoneKind::Private, &[ZoneKind::Private.number() + 1; 32]).unwrap();
        assert!(bench.held(ZoneKind::Private).is_empty(), "{:?}", bench.held(ZoneKind::Private));
        assert_eq!(bench.held(ZoneKind::Public), TREE);
        assert!(bench.library.take_cut_transfers(&OPEN).contains(&CutTransfer::Completed));
        assert_eq!(bench.library.with_index(ZoneKind::Public, |c| Ok(c.query_row("SELECT count(*) FROM transfers", [], |r| r.get::<_, i64>(0))?)).unwrap(), 0);
    }
}
