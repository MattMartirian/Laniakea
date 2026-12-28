//! Files with a password of their own (GDD 5.3; docs/protected-zones.md, part 6).
//!
//! Such a file is alone in a vault, exactly like the one of a folder with a password (`vault.rs`), so moving, deleting and
//! backing it up locked are the same thing. What is different is what is seen from outside: a file among the others and
//! not a folder. The row it leaves in its zone's index says what may be told of it while it is locked ([`Shown`]).
//!
//! The vault has the id of the file in it. So the file is the same one for whoever asks, open or not.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::ids;
use crate::library::{Library, ROOT};
use crate::model::{Item, ItemKind, ItemQuery, VaultId, ZoneKind};
use crate::movetree::MovePlan;
use crate::query::SUBTREE;
use crate::tags::normalize_tag;
use crate::zonemove::meta;

/// What `folders.vault` says of one of these. The name of its row is a [`Shown`].
pub(crate) const FILE: i64 = 3;

/// What is told of a file while it is locked. What it does not have is hidden.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Shown {
    /// Two rows of a folder cannot have the same name, but two files can show the same one.
    id: String,
    /// The title and the name of the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<(String, String)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
}

impl Shown {
    /// From the name of a row. One that cannot be read tells nothing.
    pub fn read(row: &str) -> Shown {
        serde_json::from_str(row).unwrap_or(Shown { id: String::new(), name: None, tags: None })
    }

    fn write(&self) -> String {
        serde_json::to_string(self).expect("a plain struct")
    }

    /// The tags and name of a file, as many of them as may be told.
    fn of(conn: &Connection, id: &str, name: bool, tags: bool) -> Result<Shown> {
        let row = meta(conn, id)?;
        Ok(Shown { id: id.to_owned(), name: name.then_some((row.title, row.file_name)), tags: tags.then_some(row.tags) })
    }
}

/// The row of a file with a password of its own.
pub(crate) struct FileVault {
    pub id: VaultId,
    pub parent: String,
    pub shown: Shown,
}

impl FileVault {
    /// The file as it is listed while it is locked.
    pub fn locked_item(&self, zone: ZoneKind) -> Item {
        let (title, name) = self.shown.name.clone().unwrap_or_default();
        Item {
            id: self.id.to_string(),
            folder_id: self.parent.clone(),
            zone,
            sealed: true,
            title,
            name,
            kind: ItemKind::File,
            size: 0,
            modified: 0,
            tags: self.shown.tags.clone().unwrap_or_default(),
            width: 0,
            height: 0,
            duration: None,
            missing: false,
            vault: true,
            locked: true,
            name_hidden: self.shown.name.is_none(),
            tags_hidden: self.shown.tags.is_none(),
        }
    }

    /// Marks the file as what it is, while it is open.
    pub fn mark(&self, item: &mut Item) {
        item.folder_id = self.parent.clone();
        item.vault = true;
        item.name_hidden = self.shown.name.is_none();
        item.tags_hidden = self.shown.tags.is_none();
    }

    /// Whether it belongs in a view while it is locked. What is hidden never matches, not even a filter that asks for a
    /// tag not to be there: that would be telling.
    pub fn matches(&self, query: &ItemQuery) -> bool {
        let text = query.text.trim().to_lowercase();
        let named = |(title, name): &(String, String)| title.to_lowercase().contains(&text) || name.to_lowercase().contains(&text);
        if !text.is_empty() && !self.shown.name.as_ref().is_some_and(named) {
            return false;
        }
        if query.hidden_kinds.iter().any(|kind| kind == "file") {
            return false;
        }
        if query.tags.is_empty() && query.any_tags.is_empty() {
            return true;
        }
        let Some(tags) = &self.shown.tags else { return false };
        let has = |tag: &str| tags.iter().any(|own| own.to_lowercase() == normalize_tag(tag).to_lowercase());
        query.tags.iter().all(|filter| has(&filter.tag) != filter.exclude) && (query.any_tags.is_empty() || query.any_tags.iter().any(|tag| has(tag)))
    }
}

fn read_rows(conn: &Connection, sql: &str, param: Option<&str>) -> Result<Vec<FileVault>> {
    let read = |r: &rusqlite::Row<'_>| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get::<_, String>(2)?));
    let mut stmt = conn.prepare(sql)?;
    let rows: Vec<(String, String, String)> = match param {
        Some(param) => stmt.query_map([param], read)?.collect::<rusqlite::Result<_>>()?,
        None => stmt.query_map([], read)?.collect::<rusqlite::Result<_>>()?,
    };
    Ok(rows.into_iter().filter_map(|(id, parent, name)| Some(FileVault { id: VaultId::parse(&id)?, parent, shown: Shown::read(&name) })).collect())
}

impl Library {
    /// The files with a password of their own in a folder of an index, or anywhere under it. At the root, all of them.
    pub(crate) fn file_vaults_in(&self, zone: ZoneKind, folder: &str, deep: bool) -> Vec<FileVault> {
        let read = |conn: &Connection| {
            if folder == ROOT {
                return read_rows(conn, "SELECT id, parent_id, name FROM folders WHERE vault = 3", None);
            }
            let direct = "SELECT id, parent_id, name FROM folders WHERE parent_id = ?1 AND vault = 3";
            let below = format!("{SUBTREE} SELECT f.id, f.parent_id, f.name FROM folders f JOIN sub ON sub.id = f.parent_id WHERE f.vault = 3");
            read_rows(conn, if deep { &below } else { direct }, Some(folder))
        };
        self.with_index(zone, read).unwrap_or_default()
    }

    /// The file with a password that has this id, and the zone it is in.
    pub(crate) fn file_vault(&self, id: VaultId) -> Option<(ZoneKind, FileVault)> {
        let home = self.vault_home(id)?;
        let sql = "SELECT id, parent_id, name FROM folders WHERE id = ?1 AND vault = 3";
        let row = self.with_index(home, |conn| read_rows(conn, sql, Some(&id.to_string()))).ok()?.pop()?;
        Some((home, row))
    }

    /// Whether this is a file with a password of its own, open or not.
    pub fn is_file_vault(&self, id: &str) -> bool {
        VaultId::parse(id).is_some_and(|id| self.file_vault(id).is_some())
    }

    /// Parts the files with a password of their own from the rest: they are moved and deleted as folders are, by the row
    /// they have in their zone, so they can be locked meanwhile.
    pub fn part_file_vaults(&self, items: Vec<String>) -> (Vec<String>, Vec<String>) {
        items.into_iter().partition(|id| !self.is_file_vault(id))
    }

    /// Nothing can be put in a file, though it is a folder for the index.
    pub(crate) fn refuse_file_vault(&self, folder: &str) -> Result<()> {
        if self.is_file_vault(folder) { Err(Error::InvalidRequest) } else { Ok(()) }
    }

    /// First step to give a file a password of its own, as [`Library::begin_vault`] is for a folder.
    pub fn begin_file_vault(&self, item: &str, hide_name: bool, hide_tags: bool, header: &[u8]) -> Result<VaultId> {
        let own = VaultId::parse(item).ok_or(Error::InvalidRequest)?;
        let _files = self.files_lock();
        let zone = self.zone_of_item(item);
        if zone == ZoneKind::Vault(own) {
            return Err(Error::InvalidRequest);
        }
        // A sealed file is bound to its id and keeps it. One of Public gets a new one, as whenever it is encrypted.
        let id = if zone == ZoneKind::Public { VaultId::new() } else { own };
        let (parent, mut shown) = self.with_index(zone, |conn| {
            let parent: String = conn.query_row("SELECT folder_id FROM items WHERE id = ?1", [item], |r| r.get(0))?;
            Ok((parent, Shown::of(conn, item, !hide_name, !hide_tags)?))
        })?;
        shown.id = id.to_string();
        self.make_vault(zone, id, header, |conn| {
            let sql = "INSERT INTO folders (id, parent_id, name, vault) VALUES (?1, ?2, ?3, ?4)";
            conn.execute(sql, params![id.to_string(), parent, shown.write(), FILE])?;
            Ok(())
        })
    }

    /// The zone of an item, if it is one that can be reached now.
    pub fn zone_of_plain_item(&self, id: &str) -> Option<ZoneKind> {
        let zone = self.zone_of_item(id);
        let there = self.with_index(zone, |conn| Ok(conn.query_row("SELECT 1 FROM items WHERE id = ?1", [id], |_| Ok(())).optional()?.is_some()));
        there.unwrap_or(false).then_some(zone)
    }

    /// Moves a file, alone, into the vault made for it.
    pub(crate) fn plan_file_vault(&self, zone: ZoneKind, item: &str, id: VaultId) -> Result<MovePlan> {
        let target = ZoneKind::Vault(id);
        let mut plan = MovePlan::to(target, &ids::root_id(target));
        let size = self.with_index(zone, |conn| Ok(conn.query_row("SELECT size FROM items WHERE id = ?1", [item], |r| r.get(0))?))?;
        plan.add_only_file(zone, item, size, &id.to_string());
        Ok(plan)
    }

    /// Writes in the row of an open file what `told` says may be told of it: its name and its tags.
    fn tell(&self, id: VaultId, told: impl FnOnce(&Shown) -> (bool, bool)) -> Result<()> {
        let (home, row) = self.file_vault(id).ok_or(Error::NotFound)?;
        let (name, tags) = told(&row.shown);
        let shown = self.with_zone(ZoneKind::Vault(id), |conn| Shown::of(conn, &id.to_string(), name, tags))?;
        if shown == row.shown {
            return Ok(());
        }
        self.with_index(home, |conn| {
            conn.execute("UPDATE folders SET name = ?2 WHERE id = ?1", params![id.to_string(), shown.write()])?;
            // What was told must not stay readable in the journal.
            crate::db::flush(conn)
        })
    }

    /// Chooses what is told of an open file while it is locked. What is `None` stays as it is.
    pub fn hide_of_file(&self, id: VaultId, name: Option<bool>, tags: Option<bool>) -> Result<()> {
        self.tell(id, |now| (name.map_or(now.name.is_some(), |hide| !hide), tags.map_or(now.tags.is_some(), |hide| !hide)))
    }

    /// Brings what is told of an open file up to date with it.
    pub(crate) fn settle_file_vault(&self, id: VaultId) -> Result<()> {
        self.tell(id, |now| (now.name.is_some(), now.tags.is_some()))
    }

    /// The same for all that are open: a title or some tags changed.
    pub(crate) fn settle_file_vaults(&self) {
        for zone in self.open_kinds() {
            if let ZoneKind::Vault(id) = zone {
                let _ = self.settle_file_vault(id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    use super::*;
    use crate::ids::root_of;
    use crate::model::{ImportMode, SortKey, TagFilter};
    use crate::sealer::testing::FakeSealer;
    use crate::transfer::CutTransfer;
    use crate::zones::ZoneRegistry;

    const ZONES: [ZoneKind; 3] = [ZoneKind::Public, ZoneKind::Private, ZoneKind::Hidden];

    struct Bench {
        dir: tempfile::TempDir,
        library: Library,
        sealer: FakeSealer,
    }

    fn query(folder: &str) -> ItemQuery {
        ItemQuery {
            folder_id: folder.to_owned(),
            text: String::new(),
            tags: Vec::new(),
            any_tags: Vec::new(),
            hidden_kinds: Vec::new(),
            deep: false,
            sort: SortKey::Name,
            seed: 0,
        }
    }

    fn open(root: &Path) -> Library {
        let library = Library::open_with(root, Box::new(crate::InProcessDecoder)).unwrap();
        for zone in [ZoneKind::Private, ZoneKind::Hidden] {
            let mut list = ZoneRegistry::load(&library.layout).unwrap();
            if list.find(zone).is_none() {
                list.add(&library.layout, zone).unwrap();
            }
            library.open_zone(zone, &[zone.number(); 32]).unwrap();
        }
        library
    }

    impl Bench {
        /// A library with its zones open and, in the root of one, `canary-a.txt`, with a tag, and `b.txt`. Returns the first.
        fn new(zone: ZoneKind) -> (Bench, String) {
            let dir = tempfile::tempdir().unwrap();
            let library = open(&dir.path().join("library"));
            let bench = Bench { dir, library, sealer: FakeSealer(Mutex::new(0)) };
            let files = [("canary-a.txt", "first"), ("b.txt", "second")].map(|(name, text)| {
                let path = bench.dir.path().join(name);
                fs::write(&path, text).unwrap();
                path
            });
            let plan = bench.library.plan_import(&files);
            bench.library.import_plan(root_of(zone), plan, ImportMode::Move, false, &bench.sealer, &mut |_| {}).unwrap();
            let id = bench.list(root_of(zone)).into_iter().find(|item| item.title == "canary-a").unwrap().id;
            bench.library.tag_items_across(std::slice::from_ref(&id), &["canary-tag".into()], &bench.open()).unwrap();
            (bench, id)
        }

        fn open(&self) -> Vec<ZoneKind> {
            self.library.open_kinds()
        }

        fn list_of(&self, query: &ItemQuery) -> Vec<Item> {
            let page = self.library.list_items_across(query, &self.open(), 0, 100).unwrap();
            assert_eq!(page.total, page.items.len() as u64);
            let ids: Vec<String> = page.items.iter().map(|item| item.id.clone()).collect();
            assert_eq!(self.library.list_item_ids_across(query, &self.open()).unwrap(), ids);
            assert_eq!(self.library.list_shapes_across(query, &self.open()).unwrap().len(), ids.len());
            page.items
        }

        fn list(&self, folder: &str) -> Vec<Item> {
            self.list_of(&query(folder))
        }

        fn titles(&self, query: &ItemQuery) -> Vec<String> {
            self.list_of(query).into_iter().map(|item| item.title).collect()
        }

        fn unlock(&self, id: VaultId) {
            let zone = ZoneKind::Vault(id);
            self.library.open_zone(zone, &[zone.number(); 32]).unwrap();
        }

        fn begin(&self, item: &str, hide_name: bool, hide_tags: bool) -> VaultId {
            let id = self.library.begin_file_vault(item, hide_name, hide_tags, b"header").unwrap();
            self.unlock(id);
            id
        }

        fn protect(&self, item: &str, hide_name: bool, hide_tags: bool) -> VaultId {
            let id = self.begin(item, hide_name, hide_tags);
            let done = self.library.fill_vault(id, item, false, &self.sealer, &mut |_, _| {}).unwrap();
            assert_eq!((done.folder.as_str(), done.refused, done.kept), (id.to_string().as_str(), 0, 0));
            id
        }

        fn read(&self, id: &str) -> Vec<u8> {
            match self.library.zone_of_item(id) {
                ZoneKind::Public => fs::read(self.library.item_path(&self.library.db(), id).unwrap()).unwrap(),
                zone => self.library.open_zone_item(zone, id, &self.sealer).unwrap().to_vec(),
            }
        }

        fn move_to(&self, id: &str, folder: &str) -> crate::zonemove::MoveReport {
            let plan = self.library.plan_move(&[id.to_owned()], &[], folder, &self.open()).unwrap();
            self.library.move_plan(plan, false, &self.sealer, &mut |_, _| {}).unwrap()
        }

        /// The app closed and opened again, with every zone unlocked but nothing that has a password of its own.
        fn restart(self) -> Bench {
            let Bench { dir, library, sealer } = self;
            let root = library.root().to_owned();
            drop(library);
            Bench { library: open(&root), dir, sealer }
        }

        fn with_text(&self, text: &str) -> Vec<PathBuf> {
            fn walk(dir: &Path, all: &mut Vec<PathBuf>) {
                for entry in fs::read_dir(dir).unwrap().flatten() {
                    if entry.path().is_dir() { walk(&entry.path(), all) } else { all.push(entry.path()) }
                }
            }
            let mut all = Vec::new();
            walk(self.library.root(), &mut all);
            let has = |path: &PathBuf| path.to_string_lossy().contains(text) || fs::read(path).unwrap().windows(text.len()).any(|w| w == text.as_bytes());
            all.into_iter().filter(has).collect()
        }

        fn vaults(&self) -> usize {
            ZoneRegistry::load(&self.library.layout).unwrap().vaults().count()
        }
    }

    #[test]
    fn a_file_with_a_password_stays_in_its_place_and_tells_only_what_it_may() {
        for zone in ZONES {
            for (hide_name, hide_tags) in [(false, false), (true, false), (false, true), (true, true)] {
                let (bench, item) = Bench::new(zone);
                let root = root_of(zone);
                let id = bench.protect(&item, hide_name, hide_tags);
                assert_eq!(id.to_string() == item, zone != ZoneKind::Public, "a sealed file keeps its id");
                let find = |bench: &Bench| bench.list(root).into_iter().find(|item| item.id == id.to_string()).unwrap();
                let now = find(&bench);
                assert_eq!((now.title.as_str(), now.size, &now.tags[..]), ("canary-a", 5, &["canary-tag".to_owned()][..]));
                assert!(now.vault && !now.locked && now.sealed && now.zone == zone && now.folder_id == root);
                assert_eq!((now.name_hidden, now.tags_hidden), (hide_name, hide_tags));
                assert_eq!(bench.read(&now.id), b"first");
                let tree = bench.library.tree_across(&bench.open()).unwrap();
                let node = tree.iter().find(|node| node.zone == zone).unwrap();
                assert_eq!((node.count, node.children.len()), (Some(2), 0), "it is a file and not a folder");
                assert!(node.open_files);

                let bench = bench.restart();
                let locked = find(&bench);
                assert!(locked.vault && locked.locked && locked.size == 0 && locked.modified == 0);
                assert_eq!((locked.title.as_str(), locked.name.as_str()), if hide_name { ("", "") } else { ("canary-a", "canary-a.txt") });
                assert_eq!(locked.tags.len(), usize::from(!hide_tags));
                assert_eq!(bench.library.zone_of_item(&locked.id), ZoneKind::Public, "nobody can read it");
                assert!(bench.library.tree_across(&bench.open()).unwrap().iter().all(|node| !node.open_files));
                assert!(bench.library.item_file(&locked.id).is_err());

                let by_text = ItemQuery { text: "canary".into(), ..query(root) };
                let by_tag = |exclude| ItemQuery { tags: vec![TagFilter { tag: "canary-tag".into(), exclude }], ..query(root) };
                assert_eq!(bench.list_of(&by_text).len(), usize::from(!hide_name));
                assert_eq!(bench.list_of(&by_tag(false)).len(), usize::from(!hide_tags));
                assert_eq!(bench.list_of(&by_tag(true)).len(), 1);
                assert_eq!(bench.library.list_tags_across(root, &bench.open()).unwrap().len(), usize::from(!hide_tags));
                bench.unlock(id);
                assert_eq!(bench.titles(&by_text), ["canary-a"]);
                assert_eq!(bench.titles(&by_tag(false)), ["canary-a"]);
            }
        }
    }

    #[test]
    fn what_is_told_follows_the_file_and_can_be_changed() {
        for zone in ZONES {
            let (bench, item) = Bench::new(zone);
            let vault = bench.protect(&item, false, false);
            let (id, root) = (vault.to_string(), root_of(zone));
            let library = &bench.library;
            library.set_zone_item_title(ZoneKind::Vault(vault), &id, "renamed").unwrap();
            library.tag_items_across(std::slice::from_ref(&id), &["more".into()], &bench.open()).unwrap();
            library.untag_items_across(std::slice::from_ref(&id), "canary-tag", &bench.open()).unwrap();
            library.rename_tag_across("more", "less", &bench.open()).unwrap();
            let bench = bench.restart();
            let locked = |bench: &Bench| bench.list(root).into_iter().find(|item| item.locked).unwrap();
            assert_eq!((locked(&bench).title.as_str(), &locked(&bench).tags[..]), ("renamed", &["less".to_owned()][..]));
            assert!(bench.library.hide_of_file(vault, Some(true), None).is_err(), "only while it is open");
            bench.unlock(vault);
            bench.library.hide_of_file(vault, Some(true), None).unwrap();
            let bench = bench.restart();
            assert!(locked(&bench).name_hidden && !locked(&bench).tags_hidden);
            bench.unlock(vault);
            bench.library.hide_of_file(vault, Some(false), Some(true)).unwrap();
            let bench = bench.restart();
            assert_eq!((locked(&bench).title.as_str(), locked(&bench).tags_hidden), ("renamed", true));
        }
    }

    #[test]
    fn nothing_of_a_file_of_public_stays_readable() {
        let (bench, item) = Bench::new(ZoneKind::Public);
        assert!(!bench.with_text("canary-a").is_empty() && !bench.with_text("first").is_empty());
        bench.protect(&item, true, true);
        let bench = bench.restart();
        for text in ["canary-a", "first"] {
            assert_eq!(bench.with_text(text), Vec::<PathBuf>::new(), "{text}");
        }
        let (bench, item) = Bench::new(ZoneKind::Public);
        let vault = bench.protect(&item, false, false);
        bench.library.hide_of_file(vault, Some(true), Some(true)).unwrap();
        assert_eq!(bench.restart().with_text("canary-a"), Vec::<PathBuf>::new());
    }

    #[test]
    fn a_password_that_is_taken_away_leaves_a_file_like_any_other() {
        for zone in ZONES {
            let (bench, item) = Bench::new(zone);
            let vault = bench.protect(&item, true, true);
            let done = bench.library.open_up(vault, false, &bench.sealer, &mut |_, _| {}).unwrap();
            let bench = bench.restart();
            let items = bench.list(root_of(zone));
            assert_eq!((items.len(), items[1].id == done.folder, items[1].vault), (2, true, false));
            assert_eq!((items[1].title.as_str(), items[1].tags.len()), ("canary-a", 1));
            assert_eq!(bench.read(&done.folder), b"first");
            assert_eq!(bench.vaults(), 0);
            assert!(!bench.library.layout.zone_dir(&vault.to_string()).exists());
        }
    }

    #[test]
    fn one_that_was_being_made_when_the_app_closed_never_was() {
        for zone in ZONES {
            let (bench, item) = Bench::new(zone);
            bench.begin(&item, false, false);
            let bench = bench.restart();
            assert!(bench.list(root_of(zone)).iter().all(|item| !item.vault));
            assert_eq!((bench.list(root_of(zone)).len(), bench.vaults()), (2, 0));
            assert!(bench.library.take_cut_transfers(&[]).contains(&CutTransfer::Cancelled));
            let id = bench.begin(&item, false, false);
            assert!(bench.library.fill_vault(id, &item, false, &crate::sealer::NoSealer, &mut |_, _| {}).is_err());
            assert_eq!((bench.read(&item).as_slice(), bench.vaults()), (&b"first"[..], 0));
            bench.protect(&item, false, false);
            assert_eq!(bench.list(root_of(zone)).len(), 2);
        }
    }

    #[test]
    fn it_moves_locked_and_is_told_as_a_file() {
        for from in ZONES {
            for to in ZONES.into_iter().filter(|to| *to != from) {
                let (bench, item) = Bench::new(from);
                let vault = bench.protect(&item, false, false);
                let bench = bench.restart();
                let id = vault.to_string();
                let report = bench.move_to(&id, root_of(to));
                assert_eq!((report.moved.len(), report.folders.len(), report.refused), (1, 0, 0));
                assert_eq!((report.moved[0].to.as_str(), &report.moved[0].tags[..]), (id.as_str(), &["canary-tag".to_owned()][..]));
                assert_eq!((bench.list(root_of(from)).len(), bench.titles(&query(root_of(to)))), (1, vec!["canary-a".to_owned()]));
                bench.unlock(vault);
                assert_eq!(bench.read(&id), b"first");
                let folder = if to == ZoneKind::Public {
                    bench.library.create_folder(root_of(to), "in")
                } else {
                    bench.library.create_zone_folder(to, root_of(to), "in")
                };
                let folder = folder.unwrap();
                bench.move_to(&id, &folder);
                assert_eq!(bench.titles(&query(&folder)), ["canary-a"]);
                // And with the folder it is in.
                let plan = bench.library.plan_move(&[], &[folder], root_of(from), &bench.open()).unwrap();
                bench.library.move_plan(plan, false, &bench.sealer, &mut |_, _| {}).unwrap();
                assert_eq!(bench.titles(&ItemQuery { deep: true, ..query(root_of(from)) }), ["b", "canary-a"]);
            }
        }
    }

    #[test]
    fn it_goes_to_the_trash_as_a_file_and_comes_back_locked() {
        for zone in ZONES {
            for hide in [false, true] {
                let (bench, item) = Bench::new(zone);
                let vault = bench.protect(&item, hide, hide);
                let delete = |bench: &Bench| {
                    let (items, folders) = bench.library.part_file_vaults(vec![vault.to_string()]);
                    assert!(items.is_empty());
                    let folder = &folders[0];
                    (if zone == ZoneKind::Public { bench.library.delete_folder(folder) } else { bench.library.delete_zone_folder(zone, folder) }).unwrap();
                };
                delete(&bench);
                assert!(!bench.library.is_zone_open(ZoneKind::Vault(vault)));
                assert_eq!(bench.list(root_of(zone)).len(), 1);
                let entry = bench.library.list_trash(zone).unwrap().remove(0);
                assert_eq!((entry.kind.as_str(), entry.vault, entry.path.as_str()), ("item", true, ""));
                assert_eq!((entry.name.as_str(), entry.tags.len()), if hide { ("", 0) } else { ("canary-a.txt", 1) });
                bench.library.restore_trash(zone, &entry.id).unwrap();
                assert!(bench.list(root_of(zone)).iter().any(|item| item.locked));
                bench.unlock(vault);
                assert_eq!(bench.read(&vault.to_string()), b"first");
                delete(&bench);
                bench.library.empty_trash(zone).unwrap();
                assert_eq!(bench.vaults(), 0);
                assert!(!bench.library.layout.zone_dir(&vault.to_string()).exists());
            }
        }
    }

    #[test]
    fn it_can_be_in_a_folder_with_a_password_and_nothing_can_be_put_in_it() {
        for zone in ZONES {
            let (bench, item) = Bench::new(zone);
            let root = root_of(zone);
            let library = &bench.library;
            let folder = if zone == ZoneKind::Public { library.create_folder(root, "in") } else { library.create_zone_folder(zone, root, "in") }.unwrap();
            bench.move_to(&item, &folder);
            let item = bench.list(&folder)[0].id.clone();
            let file = bench.protect(&item, false, false);
            let outer = library.begin_vault(&folder, false, b"header").unwrap();
            bench.unlock(outer);
            library.fill_vault(outer, &folder, false, &bench.sealer, &mut |_, _| {}).unwrap();
            assert_eq!(bench.titles(&query(&outer.to_string())), ["canary-a"]);
            assert_eq!(bench.titles(&ItemQuery { deep: true, ..query(root) }), ["b", "canary-a"]);
            library.close_zone(ZoneKind::Vault(outer));
            assert!(!library.is_zone_open(ZoneKind::Vault(file)));
            assert_eq!(bench.titles(&ItemQuery { deep: true, ..query(root) }), ["b"]);
            bench.unlock(outer);
            assert!(bench.list(&outer.to_string())[0].locked);
            bench.unlock(file);

            let id = file.to_string();
            let other = bench.list(root)[0].id.clone();
            assert!(library.plan_move(&[other], &[], &id, &bench.open()).is_err());
            assert!(library.create_zone_folder(ZoneKind::Vault(file), &id, "x").is_err());
            assert!(library.begin_file_vault(&id, false, false, b"header").is_err());
            assert!(library.rename_folder(&id, "x").is_err());
        }
    }

    #[test]
    fn it_comes_after_the_rest_in_the_order_of_the_user() {
        let (bench, item) = Bench::new(ZoneKind::Public);
        let root = root_of(ZoneKind::Public);
        let id = bench.protect(&item, false, false).to_string();
        let manual = ItemQuery { sort: SortKey::Manual, ..query(root) };
        assert_eq!(bench.titles(&manual), ["b", "canary-a"]);
        let other = bench.list(root)[0].id.clone();
        bench.library.reorder_items(root, &[id.clone(), other], None).unwrap();
        bench.library.reorder_items(root, &[id], None).unwrap();
        assert_eq!(bench.titles(&manual), ["b", "canary-a"]);
    }
}
