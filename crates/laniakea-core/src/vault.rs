//! Folders with a password of their own (GDD 5.3), called vaults here (docs/protected-zones.md, part 5).
//!
//! What such a folder holds leaves the index of its zone for one of its own, encrypted with a key of its own and in a
//! directory of its own, exactly as a protected zone does ([`ZoneKind::Vault`]). Whoever opened the zone around it sees a
//! folder that is locked, with its name unless that is hidden too, and nothing else: not how many files it has, nor what
//! they are called.
//!
//! In its zone's index it stays as a row with the vault's id and nothing under it. So moving, renaming or deleting the
//! folder touches that row and never what is inside. A file with a password of its own is alone in one (`filevault.rs`).

use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::{Error, Result};
use crate::filevault::FILE;
use crate::headers::store_header;
use crate::ids;
use crate::library::Library;
use crate::model::{VaultId, ZoneKind};
use crate::movetree::MovePlan;
use crate::names::check_name;
use crate::sealer::Sealer;
use crate::transfer::{Stopped, free_folder_name};
use crate::watch::Watch;
use crate::zones::ZoneRegistry;

/// There, and not empty, while what goes into a new vault has not all arrived.
const MAKING: &str = "making";

/// The folder's name in its zone's index is its id, and the real one is in the vault.
pub(crate) const NAME_HIDDEN: i64 = 2;
const NAME_SHOWN: i64 = 1;

/// What the index of a zone says of a folder with a password of its own.
struct Stub {
    parent: String,
    name: String,
    flag: i64,
}

fn stub(conn: &Connection, id: VaultId) -> Result<Stub> {
    let sql = "SELECT parent_id, name, vault FROM folders WHERE id = ?1 AND vault > 0";
    Ok(conn.query_row(sql, [id.to_string()], |r| Ok(Stub { parent: r.get(0)?, name: r.get(1)?, flag: r.get(2)? }))?)
}

/// The name kept inside a vault: the folder's, when it is hidden outside, or the one it is about to have.
fn set_inner_name(conn: &Connection, id: VaultId, name: &str) -> Result<()> {
    conn.execute("UPDATE folders SET name = ?2 WHERE id = ?1", params![id.to_string(), name])?;
    Ok(())
}

impl Library {
    /// The open zone, or Public, that has the folder of a vault.
    pub(crate) fn vault_home(&self, id: VaultId) -> Option<ZoneKind> {
        let has = |zone: &ZoneKind| self.with_index(*zone, |conn| stub(conn, id)).is_ok();
        self.open_kinds().into_iter().chain([ZoneKind::Public]).filter(|zone| *zone != ZoneKind::Vault(id)).find(has)
    }

    /// A zone and the ones around it, from the inside out.
    pub fn zones_around(&self, zone: ZoneKind) -> Vec<ZoneKind> {
        let mut chain = vec![zone];
        while let Some(ZoneKind::Vault(id)) = chain.last().copied()
            && let Some(home) = self.vault_home(id)
            && !chain.contains(&home)
        {
            chain.push(home);
        }
        chain
    }

    /// Public, Private or Hidden: where the user sees what is in `zone`.
    pub fn shown_zone(&self, zone: ZoneKind) -> ZoneKind {
        match self.zones_around(zone).last() {
            Some(ZoneKind::Vault(_)) | None => ZoneKind::Public,
            Some(shown) => *shown,
        }
    }

    /// The vaults that are open and in `zone`, directly or inside one another.
    pub fn open_vaults_in(&self, zone: ZoneKind) -> Vec<ZoneKind> {
        let vaults = self.open_kinds().into_iter().filter(|kind| matches!(kind, ZoneKind::Vault(_)));
        vaults.filter(|vault| self.zones_around(*vault)[1..].contains(&zone)).collect()
    }

    /// The ids of the folders of `zone` under `folder`, itself included, that have a password of their own.
    pub(crate) fn vaults_under(&self, zone: ZoneKind, folder: &str) -> Vec<VaultId> {
        let sql = format!("{} SELECT f.id FROM folders f JOIN sub ON sub.id = f.id WHERE f.vault > 0", crate::query::SUBTREE);
        let read = |conn: &Connection| Ok(conn.prepare(&sql)?.query_map([folder], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?);
        self.with_index(zone, read).unwrap_or_default().iter().filter_map(|id| VaultId::parse(id)).collect()
    }

    /// The real name of a folder with a password of its own, if it can be known now.
    pub(crate) fn vault_name(&self, id: VaultId) -> Result<String> {
        let home = self.vault_home(id).ok_or(Error::NotFound)?;
        let row = self.with_index(home, |conn| stub(conn, id))?;
        if row.flag == NAME_SHOWN {
            return Ok(row.name);
        }
        self.with_zone(ZoneKind::Vault(id), |conn| Ok(conn.query_row("SELECT name FROM folders WHERE id = ?1", [id.to_string()], |r| r.get(0))?))
    }

    /// Whether the folder of a vault is in Public or in a zone that is open, so that it can be opened.
    pub fn has_vault(&self, id: VaultId) -> bool {
        self.vault_home(id).is_some()
    }

    /// Whether the name of a vault can only be read with it open.
    pub fn is_vault_name_hidden(&self, id: VaultId) -> bool {
        let row = self.vault_home(id).and_then(|home| self.with_index(home, |conn| stub(conn, id)).ok());
        row.is_none_or(|row| row.flag == NAME_HIDDEN)
    }

    /// The names of the folders down to an open vault, itself included, from the zone it is shown in.
    pub(crate) fn vault_path(&self, vault: ZoneKind) -> Result<String> {
        let mut path = Vec::new();
        for zone in self.zones_around(vault) {
            let ZoneKind::Vault(id) = zone else { break };
            let home = self.vault_home(id).ok_or(Error::NotFound)?;
            path.push(self.vault_name(id)?);
            let mut above = self.with_index(home, |conn| Self::folder_names(conn, &stub(conn, id)?.parent))?;
            above.reverse();
            path.extend(above);
        }
        path.reverse();
        Ok(path.join("/"))
    }

    fn making(&self, id: VaultId) -> PathBuf {
        self.layout.zone_dir(&id.to_string()).join(MAKING)
    }

    /// First step to give `folder` a password of its own: makes the vault, empty, beside it. `header` holds its key,
    /// wrapped by that password and by the master (see the key guardian). Open it then and call [`Library::fill_vault`];
    /// if that never happens it is gone the next time the library opens.
    pub fn begin_vault(&self, folder: &str, hide_name: bool, header: &[u8]) -> Result<VaultId> {
        if VaultId::parse(folder).is_none() {
            return Err(Error::InvalidRequest);
        }
        let _files = self.files_lock();
        let zone = self.zone_holding_folder(folder);
        let (parent, name, vault): (String, String, i64) = self.with_index(zone, |conn| {
            Ok(conn.query_row("SELECT parent_id, name, vault FROM folders WHERE id = ?1", [folder], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?)
        })?;
        if vault > 0 {
            return Err(Error::InvalidRequest);
        }
        let id = VaultId::new();
        self.make_vault(zone, id, header, |conn| {
            let dir = if zone == ZoneKind::Public { Some(self.folder_dir(conn, &parent)?) } else { None };
            let name = if hide_name { id.to_string() } else { free_folder_name(conn, &parent, &name, dir.as_deref())? };
            let flag = if hide_name { NAME_HIDDEN } else { NAME_SHOWN };
            conn.execute("INSERT INTO folders (id, parent_id, name, vault) VALUES (?1, ?2, ?3, ?4)", params![id.to_string(), parent, name, flag])?;
            Ok(())
        })
    }

    /// Makes an empty vault in `zone`, where `show` adds the row that stands for it.
    pub(crate) fn make_vault(&self, zone: ZoneKind, id: VaultId, header: &[u8], show: impl FnOnce(&Connection) -> Result<()>) -> Result<VaultId> {
        let within = if let ZoneKind::Vault(outer) = zone { Some(outer) } else { None };
        ZoneRegistry::load(&self.layout)?.add_vault(&self.layout, id, within)?;
        let made = (|| {
            let mut making = File::create(self.making(id))?;
            making.write_all(b"1")?;
            making.sync_all()?;
            store_header(&self.layout.zone_header(&id.to_string()), header)?;
            self.with_index(zone, show)
        })();
        if made.is_err() {
            let _ = self.discard(&[id]);
        }
        made.map(|()| id)
    }

    /// Moves everything in `folder` into the vault made for it, which must be open and takes its place and its name. It can
    /// be a file too. Either all of it goes or it stays as it was, without a password, and there is no vault.
    pub fn fill_vault(
        &self,
        id: VaultId,
        folder: &str,
        leave_out: bool,
        sealer: &dyn Sealer,
        watch: &mut dyn Watch<(u64, u64)>,
    ) -> std::result::Result<Protected, Stopped> {
        let file = self.file_vault(id).is_some();
        let done = (|| {
            if file {
                let zone = self.zone_of_plain_item(folder).ok_or(Error::NotFound)?;
                return self.carry_out(self.plan_file_vault(zone, folder, id)?, leave_out, sealer, watch);
            }
            let zone = self.zone_holding_folder(folder);
            let name: String = self.with_index(zone, |conn| Ok(conn.query_row("SELECT name FROM folders WHERE id = ?1", [folder], |r| r.get(0))?))?;
            self.with_zone(ZoneKind::Vault(id), |conn| set_inner_name(conn, id, &name))?;
            self.carry_out(self.plan_contents(zone, folder, ZoneKind::Vault(id))?, leave_out, sealer, watch)
        })();
        match done {
            Ok(done) => {
                let _ = self.settle_vault(id);
                self.unsettle();
                Ok(done)
            }
            Err(stopped) => {
                let _ = self.drop_vault(id);
                Err(stopped)
            }
        }
    }

    /// What giving a folder, or a file, a password would move, to know its size and what cannot go.
    pub fn plan_vault(&self, folder: &str) -> Result<MovePlan> {
        // The id is not used: there is no vault yet.
        if let Some(zone) = self.zone_of_plain_item(folder) {
            return self.plan_file_vault(zone, folder, VaultId::new());
        }
        self.plan_contents(self.zone_holding_folder(folder), folder, ZoneKind::Vault(VaultId::new()))
    }

    /// What taking the password of a folder, or a file, away takes. It must be open, and its trash empty: that cannot go with it.
    pub fn plan_open_up(&self, id: VaultId) -> Result<MovePlan> {
        let zone = ZoneKind::Vault(id);
        let home = self.vault_home(id).ok_or(Error::NotFound)?;
        if self.with_zone(zone, |conn| Ok(conn.query_row("SELECT EXISTS (SELECT 1 FROM trash)", [], |r| r.get(0))?))? {
            return Err(Error::TrashNotEmpty);
        }
        let parent = self.with_index(home, |conn| stub(conn, id))?.parent;
        let mut plan = MovePlan::to(home, &parent);
        if self.file_vault(id).is_some() {
            self.with_zone(zone, |conn| plan.add_contents(conn, zone, &id.to_string()))?;
            return Ok(plan);
        }
        let name = self.vault_name(id)?;
        self.with_zone(zone, |conn| plan.add_whole(conn, zone, &id.to_string(), &name))?;
        Ok(plan)
    }

    /// Takes the password of a folder away: what is in it goes back to the zone around it, all or nothing. Returns the id
    /// of the folder it is now.
    pub fn open_up(&self, id: VaultId, leave_out: bool, sealer: &dyn Sealer, watch: &mut dyn Watch<(u64, u64)>) -> std::result::Result<Protected, Stopped> {
        let plan = self.plan_open_up(id)?;
        if self.file_vault(id).is_none() {
            // Should it stop halfway, this is what gives the folder its name back.
            let name = self.vault_name(id)?;
            self.with_zone(ZoneKind::Vault(id), |conn| set_inner_name(conn, id, &name))?;
        }
        let done = self.carry_out(plan, leave_out, sealer, watch);
        // Still there if something stayed in it.
        let _ = self.settle_vault(id);
        self.unsettle();
        done
    }

    fn plan_contents(&self, zone: ZoneKind, folder: &str, target: ZoneKind) -> Result<MovePlan> {
        if zone == ZoneKind::Public {
            // What was added from the Explorer goes too: the folder disappears from there.
            self.scan()?;
        }
        let mut plan = MovePlan::to(target, &ids::root_id(target));
        self.with_index(zone, |conn| plan.add_contents(conn, zone, folder))?;
        Ok(plan)
    }

    fn carry_out(
        &self,
        mut plan: MovePlan,
        leave_out: bool,
        sealer: &dyn Sealer,
        watch: &mut dyn Watch<(u64, u64)>,
    ) -> std::result::Result<Protected, Stopped> {
        plan.leave_out(leave_out);
        let file = plan.is_file();
        let done = self.transfer_plan(&plan, sealer, watch)?;
        let refused = done.items.iter().filter(|to| to.is_none()).count() as u64;
        let now = if file { done.items.first().cloned().flatten() } else { done.folders.first().cloned() };
        Ok(Protected { folder: now.unwrap_or_default(), refused, kept: done.kept })
    }

    /// Gives the folder of an open vault the name it was meant to have, when making it, or undoing it, was cut before
    /// that.
    pub(crate) fn settle_vault(&self, id: VaultId) -> Result<()> {
        let home = self.vault_home(id).ok_or(Error::NotFound)?;
        let row = self.with_index(home, |conn| stub(conn, id))?;
        if row.flag == FILE {
            return self.settle_file_vault(id);
        }
        let inner = ZoneKind::Vault(id);
        let wanted: String = self.with_zone(inner, |conn| Ok(conn.query_row("SELECT name FROM folders WHERE id = ?1", [id.to_string()], |r| r.get(0))?))?;
        if row.flag == NAME_HIDDEN || wanted.is_empty() {
            return Ok(());
        }
        self.with_index(home, |conn| {
            let dir = if home == ZoneKind::Public { Some(self.folder_dir(conn, &row.parent)?) } else { None };
            let free = free_folder_name(conn, &row.parent, &wanted, dir.as_deref())?;
            if free == wanted || row.name == id.to_string() {
                conn.execute("UPDATE folders SET name = ?2 WHERE id = ?1", params![id.to_string(), free])?;
            }
            Ok(())
        })?;
        self.with_zone(inner, |conn| set_inner_name(conn, id, ""))
    }

    /// Brings the folders with a password of a zone that has just opened in line with the disk.
    pub(crate) fn settle_vaults(&self, zone: ZoneKind) -> Result<()> {
        self.forget_lost_vaults(zone)?;
        if let ZoneKind::Vault(id) = zone { self.settle_vault(id) } else { Ok(()) }
    }

    /// Drops from the index the folders whose vault was never finished. One that is on the list, or whose directory is
    /// there, is never touched.
    fn forget_lost_vaults(&self, zone: ZoneKind) -> Result<()> {
        let known: Vec<VaultId> = ZoneRegistry::load(&self.layout)?.vaults().collect();
        self.with_index(zone, |conn| {
            let all: Vec<String> = conn.prepare("SELECT id FROM folders WHERE vault > 0")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            for id in all {
                if VaultId::parse(&id).is_some_and(|v| !known.contains(&v)) && !self.layout.zone_dir(&id).exists() {
                    conn.execute("DELETE FROM folders WHERE id = ?1", [&id])?;
                }
            }
            Ok(())
        })
    }

    /// Clears the vaults that were being made when the app was closed. Their folders are as they were: no original is
    /// touched until the mark is gone. Says whether there was one.
    pub(crate) fn discard_unmade_vaults(&self) -> Result<bool> {
        let unmade: Vec<VaultId> =
            ZoneRegistry::load(&self.layout)?.vaults().filter(|id| fs::metadata(self.making(*id)).is_ok_and(|making| making.len() > 0)).collect();
        if !unmade.is_empty() {
            self.discard(&unmade)?;
        }
        self.forget_lost_vaults(ZoneKind::Public)?;
        Ok(!unmade.is_empty())
    }

    /// Notes that everything has arrived in a new vault. From here on its originals may go.
    pub(crate) fn vault_is_made(&self, id: VaultId) -> Result<()> {
        let path = self.making(id);
        if path.exists() {
            // Emptied and flushed first: a deletion alone could be lost with the power.
            let making = File::options().write(true).open(&path)?;
            making.set_len(0)?;
            making.sync_all()?;
            drop(making);
            let _ = fs::remove_file(path);
        }
        Ok(())
    }

    /// Deletes the directories of some vaults, and with each its key, and takes them off the list.
    fn discard(&self, ids: &[VaultId]) -> Result<()> {
        for id in ids {
            match fs::remove_dir_all(self.layout.zone_dir(&id.to_string())) {
                Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err.into()),
                _ => {}
            }
        }
        ZoneRegistry::load(&self.layout)?.forget_vaults(&self.layout, ids)
    }

    /// Deletes for good the vaults of folders that leave the trash, and any that was inside them.
    pub(crate) fn destroy_vaults(&self, ids: &[VaultId]) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }
        self.discard(&ZoneRegistry::load(&self.layout)?.with_inner(ids))
    }

    /// Writes down which vault, if any, each of these is inside of now.
    pub(crate) fn write_down_places(&self, ids: &[VaultId]) {
        let _files = self.files_lock();
        for id in ids {
            let within = if let Some(ZoneKind::Vault(outer)) = self.vault_home(*id) { Some(outer) } else { None };
            let _ = ZoneRegistry::load(&self.layout).and_then(|mut list| list.place_vaults(&self.layout, &[*id], within));
        }
    }

    /// Undoes a vault that holds nothing, with its folder.
    pub fn drop_vault(&self, id: VaultId) -> Result<()> {
        let home = self.vault_home(id);
        self.close_zone(ZoneKind::Vault(id));
        self.discard(&[id])?;
        match home {
            Some(home) => self.with_index(home, |conn| Ok(conn.execute("DELETE FROM folders WHERE id = ?1 AND vault > 0", [id.to_string()]).map(drop)?)),
            None => Ok(()),
        }
    }

    /// Renames a folder with a password of its own. A hidden name can only be changed while it is open.
    pub(crate) fn rename_vault(&self, id: VaultId, name: &str) -> Result<()> {
        let name = check_name(name)?;
        self.refuse_file_vault(&id.to_string())?;
        let home = self.vault_home(id).ok_or(Error::NotFound)?;
        let row = self.with_index(home, |conn| stub(conn, id))?;
        if row.flag == NAME_HIDDEN {
            return self.with_zone(ZoneKind::Vault(id), |conn| set_inner_name(conn, id, &name));
        }
        self.with_index(home, |conn| {
            let taken = "SELECT 1 FROM folders WHERE parent_id = ?1 AND name = ?2 COLLATE NOCASE AND id != ?3";
            let taken = conn.query_row(taken, params![row.parent, name, id.to_string()], |_| Ok(())).optional()?.is_some();
            if taken || (home == ZoneKind::Public && self.folder_dir(conn, &row.parent)?.join(&name).exists()) {
                return Err(Error::NameTaken);
            }
            conn.execute("UPDATE folders SET name = ?2 WHERE id = ?1", params![id.to_string(), name])?;
            Ok(())
        })
    }

    /// Hides the name of an open vault while it is locked, or shows it again.
    pub fn hide_vault_name(&self, id: VaultId, hide: bool) -> Result<()> {
        self.refuse_file_vault(&id.to_string())?;
        let home = self.vault_home(id).ok_or(Error::NotFound)?;
        let name = self.vault_name(id)?;
        let parent = self.with_index(home, |conn| stub(conn, id))?.parent;
        if hide {
            // Inside first: cut in between, the name is in both places and not in none.
            self.with_zone(ZoneKind::Vault(id), |conn| set_inner_name(conn, id, &name))?;
        }
        self.with_index(home, |conn| {
            let (name, flag) = if hide {
                (id.to_string(), NAME_HIDDEN)
            } else {
                let dir = if home == ZoneKind::Public { Some(self.folder_dir(conn, &parent)?) } else { None };
                (free_folder_name(conn, &parent, &name, dir.as_deref())?, NAME_SHOWN)
            };
            conn.execute("UPDATE folders SET name = ?2, vault = ?3 WHERE id = ?1", params![id.to_string(), name, flag])?;
            // The old name must not stay readable in the journal.
            crate::db::flush(conn)
        })?;
        if hide { Ok(()) } else { self.with_zone(ZoneKind::Vault(id), |conn| set_inner_name(conn, id, "")) }
    }
}

/// What giving a folder a password, or taking it away, did.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Protected {
    /// The id the folder, or the file, has now.
    pub folder: String,
    /// Files that could not come and stayed where they were.
    pub refused: u64,
    /// Originals that could not be deleted, though their copies arrived.
    pub kept: u64,
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Mutex;

    use super::*;
    use crate::ids::{PUBLIC_ROOT, root_of};
    use crate::model::{FolderNode, ImportMode, ItemQuery, SortKey};
    use crate::sealer::testing::FakeSealer;
    use crate::transfer::CutTransfer;

    const ZONES: [ZoneKind; 3] = [ZoneKind::Public, ZoneKind::Private, ZoneKind::Hidden];
    const TREE: [&str; 5] = ["canary-trip", "canary-trip/a.txt=first", "canary-trip/day", "canary-trip/day/b.txt=second", "canary-trip/empty"];

    struct Bench {
        dir: tempfile::TempDir,
        library: Library,
        sealer: FakeSealer,
    }

    fn query(folder: &str, text: &str) -> ItemQuery {
        let (folder_id, text) = (folder.to_owned(), text.to_owned());
        ItemQuery { folder_id, text, tags: Vec::new(), any_tags: Vec::new(), hidden_kinds: Vec::new(), deep: true, sort: SortKey::Name, seed: 0 }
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
        /// A library with its zones open, and in one of them a folder `canary-trip` with files in it and under it.
        fn new(zone: ZoneKind) -> (Bench, String) {
            let dir = tempfile::tempdir().unwrap();
            let library = open(&dir.path().join("library"));
            let bench = Bench { dir, library, sealer: FakeSealer(Mutex::new(0)) };
            let trip = bench.dir.path().join("canary-trip");
            for folder in ["day", "empty"] {
                fs::create_dir_all(trip.join(folder)).unwrap();
            }
            fs::write(trip.join("a.txt"), "first").unwrap();
            fs::write(trip.join("day/b.txt"), "second").unwrap();
            let plan = bench.library.plan_import(&[trip]);
            bench.library.import_plan(root_of(zone), plan, ImportMode::Move, false, &bench.sealer, &mut |_| {}).unwrap();
            let folder = bench.folder(zone, "canary-trip");
            (bench, folder)
        }

        fn folder(&self, zone: ZoneKind, name: &str) -> String {
            self.library.with_index(zone, |c| Ok(c.query_row("SELECT id FROM folders WHERE name = ?1", [name], |r| r.get(0))?)).unwrap()
        }

        fn begin(&self, folder: &str, hide: bool) -> VaultId {
            let id = self.library.begin_vault(folder, hide, b"header").unwrap();
            self.unlock(id);
            id
        }

        fn unlock(&self, id: VaultId) {
            let zone = ZoneKind::Vault(id);
            self.library.open_zone(zone, &[zone.number(); 32]).unwrap();
        }

        fn protect(&self, folder: &str, hide: bool) -> VaultId {
            let id = self.begin(folder, hide);
            let done = self.library.fill_vault(id, folder, false, &self.sealer, &mut |_| {}).unwrap();
            assert_eq!((done.refused, done.kept), (0, 0));
            id
        }

        fn delete(&self, zone: ZoneKind, id: VaultId) {
            let id = id.to_string();
            let files = if zone == ZoneKind::Public { self.library.delete_folder(&id) } else { self.library.delete_zone_folder(zone, &id) };
            assert_eq!(files.unwrap(), 0);
        }

        fn tree(&self) -> Vec<FolderNode> {
            self.library.tree_across(&self.library.open_kinds()).unwrap()
        }

        fn node(&self, id: &str) -> FolderNode {
            fn find(nodes: &[FolderNode], id: &str) -> Option<FolderNode> {
                nodes.iter().find_map(|n| if n.id == id { Some(n.clone()) } else { find(&n.children, id) })
            }
            find(&self.tree(), id).expect("the folder is in the tree")
        }

        /// Every folder and file (`path=content`) shown in a zone, sorted.
        fn held(&self, zone: ZoneKind) -> Vec<String> {
            let mut out = Vec::new();
            let root = self.tree().into_iter().find(|node| node.zone == zone).unwrap();
            self.walk(&root, "", &mut out);
            out.sort();
            out
        }

        fn walk(&self, node: &FolderNode, path: &str, out: &mut Vec<String>) {
            let zone = self.library.zone_of_folder(&node.id);
            let read = |c: &Connection| {
                let mut stmt = c.prepare("SELECT id, file_name FROM items WHERE folder_id = ?1")?;
                Ok(stmt.query_map([&node.id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<(String, String)>>>()?)
            };
            for (id, name) in if node.locked { Vec::new() } else { self.library.with_index(zone, read).unwrap() } {
                let bytes = match zone {
                    ZoneKind::Public => fs::read(self.library.item_path(&self.library.db(), &id).unwrap()).unwrap(),
                    _ => self.library.open_zone_item(zone, &id, &self.sealer).unwrap().to_vec(),
                };
                out.push(format!("{path}{name}={}", String::from_utf8(bytes).unwrap()));
            }
            for child in &node.children {
                out.push(format!("{path}{}", child.name));
                self.walk(child, &format!("{path}{}/", child.name), out);
            }
        }

        fn move_to(&self, folder: &str, to: &str) {
            let open = self.library.open_kinds();
            let plan = self.library.plan_move(&[], &[folder.to_owned()], to, &open).unwrap();
            self.library.move_plan(plan, false, &self.sealer, &mut |_| {}).unwrap();
        }

        /// The app closed and opened again, and every zone unlocked but no folder with a password of its own.
        fn restart(self) -> Bench {
            let Bench { dir, library, sealer } = self;
            let root = library.root().to_owned();
            drop(library);
            Bench { library: open(&root), dir, sealer }
        }

        fn vaults(&self) -> Vec<VaultId> {
            ZoneRegistry::load(&self.library.layout).unwrap().vaults().collect()
        }

        /// The files of the library that have `text` anywhere in them or in their path.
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

        fn find(&self, folder: &str, text: &str) -> Vec<String> {
            let query = query(folder, text);
            let open = self.library.open_kinds();
            let page = self.library.list_items_across(&query, &open, 0, 100).unwrap();
            assert_eq!(self.library.list_item_ids_across(&query, &open).unwrap().len() as u64, page.total);
            page.items.into_iter().map(|item| item.title).collect()
        }
    }

    #[test]
    fn a_folder_with_a_password_says_nothing_while_it_is_locked_and_shows_all_when_it_opens() {
        for zone in ZONES {
            let (bench, folder) = Bench::new(zone);
            let id = bench.protect(&folder, false);
            assert_eq!(bench.held(zone), TREE, "{zone:?}");
            let node = bench.node(&id.to_string());
            assert!((node.vault, node.sealed, node.locked, node.zone) == (true, true, false, zone));

            let bench = bench.restart();
            assert_eq!(bench.held(zone), ["canary-trip"]);
            let node = bench.node(&id.to_string());
            assert!(node.locked && node.count.is_none() && node.children.is_empty());
            assert!(bench.find(root_of(zone), "a").is_empty(), "nothing in it can be searched");
            assert!(bench.library.list_items(&query(&id.to_string(), ""), 0, 10).is_err());

            bench.unlock(id);
            assert_eq!(bench.held(zone), TREE);
            assert_eq!(bench.find(root_of(zone), ""), ["a", "b"]);
            assert_eq!(bench.find(&id.to_string(), ""), ["a", "b"]);
        }
    }

    #[test]
    fn a_hidden_name_is_only_known_inside() {
        for zone in ZONES {
            let (bench, folder) = Bench::new(zone);
            let id = bench.protect(&folder, true);
            assert_eq!(bench.held(zone), TREE);
            bench.library.rename_folder(&id.to_string(), "canary-other").unwrap_or_else(|err| panic!("{zone:?} {err}"));
            assert_eq!(bench.node(&id.to_string()).name, "canary-other");

            let bench = bench.restart();
            let node = bench.node(&id.to_string());
            assert!(node.name_hidden && node.name.is_empty());
            assert!(bench.library.rename_folder(&id.to_string(), "x").is_err());

            bench.unlock(id);
            bench.library.hide_vault_name(id, false).unwrap();
            let bench = bench.restart();
            assert_eq!(bench.held(zone), ["canary-other"]);
            bench.unlock(id);
            bench.library.hide_vault_name(id, true).unwrap();
            let bench = bench.restart();
            assert_eq!(bench.held(zone), [""]);
        }
    }

    #[test]
    fn nothing_of_a_folder_of_public_stays_readable() {
        let (bench, folder) = Bench::new(ZoneKind::Public);
        assert!(!bench.with_text("canary-trip").is_empty() && !bench.with_text("second").is_empty());
        bench.protect(&folder, true);
        let bench = bench.restart();
        for text in ["canary-trip", "second", "b.txt"] {
            assert_eq!(bench.with_text(text), Vec::<PathBuf>::new(), "{text}");
        }
    }

    #[test]
    fn a_password_that_is_taken_away_leaves_a_folder_like_any_other() {
        for zone in ZONES {
            for hide in [false, true] {
                let (bench, folder) = Bench::new(zone);
                let id = bench.protect(&folder, hide);
                let done = bench.library.open_up(id, false, &bench.sealer, &mut |_| {}).unwrap();
                assert_eq!(bench.held(zone), TREE);
                assert!(!bench.node(&done.folder).vault);
                assert!(bench.vaults().is_empty());
                assert!(!bench.library.layout.zone_dir(&id.to_string()).exists());
                assert_eq!(bench.restart().held(zone), TREE);
            }
        }
    }

    #[test]
    fn a_password_is_not_taken_away_while_the_folder_has_a_trash() {
        let (bench, folder) = Bench::new(ZoneKind::Private);
        let id = bench.protect(&folder, false);
        let day = bench.folder(ZoneKind::Vault(id), "day");
        bench.library.delete_zone_folder(ZoneKind::Vault(id), &day).unwrap();
        let refused = bench.library.open_up(id, false, &bench.sealer, &mut |_| {});
        assert!(matches!(refused, Err(Stopped { error: Error::TrashNotEmpty, .. })));
        bench.library.empty_trash(ZoneKind::Vault(id)).unwrap();
        bench.library.open_up(id, false, &bench.sealer, &mut |_| {}).unwrap();
        assert_eq!(bench.held(ZoneKind::Private), ["canary-trip", "canary-trip/a.txt=first", "canary-trip/empty"]);
    }

    #[test]
    fn one_that_was_being_made_when_the_app_closed_never_was() {
        for zone in ZONES {
            for hide in [false, true] {
                let (bench, folder) = Bench::new(zone);
                bench.begin(&folder, hide);
                let bench = bench.restart();
                assert_eq!(bench.held(zone), TREE, "{zone:?}");
                assert!(bench.vaults().is_empty());
                assert!(bench.library.take_cut_transfers(&[]).contains(&CutTransfer::Cancelled));
                bench.protect(&folder, hide);
                assert_eq!(bench.held(zone), TREE);
            }
        }
    }

    #[test]
    fn one_that_is_stopped_never_was() {
        for zone in ZONES {
            let (bench, folder) = Bench::new(zone);
            let id = bench.begin(&folder, false);
            let stopped = bench.library.fill_vault(id, &folder, false, &crate::sealer::NoSealer, &mut |_| {});
            assert!(stopped.is_err());
            assert_eq!(bench.held(zone), TREE);
            assert!(bench.vaults().is_empty());
        }
    }

    #[test]
    fn they_can_be_one_inside_another_and_close_together() {
        let (bench, folder) = Bench::new(ZoneKind::Private);
        let day = bench.folder(ZoneKind::Private, "day");
        let inner = bench.protect(&day, false);
        let outer = bench.protect(&folder, false);
        assert_eq!(bench.held(ZoneKind::Private), TREE);
        assert_eq!(bench.library.shown_zone(ZoneKind::Vault(inner)), ZoneKind::Private);
        assert_eq!(bench.find(root_of(ZoneKind::Private), ""), ["a", "b"]);

        bench.library.close_zone(ZoneKind::Vault(outer));
        assert!(!bench.library.is_zone_open(ZoneKind::Vault(inner)), "nobody can see it");
        bench.unlock(outer);
        assert_eq!(bench.held(ZoneKind::Private).len(), 4, "the inner one is locked");
        bench.unlock(inner);
        assert_eq!(bench.held(ZoneKind::Private), TREE);

        bench.library.open_up(outer, false, &bench.sealer, &mut |_| {}).unwrap();
        assert_eq!(bench.vaults(), [inner]);
        assert_eq!(bench.held(ZoneKind::Private), TREE);
    }

    #[test]
    fn it_moves_between_zones_without_being_opened() {
        for from in ZONES {
            for to in ZONES.into_iter().filter(|to| *to != from) {
                for hide in [false, true] {
                    let (bench, folder) = Bench::new(from);
                    let id = bench.protect(&folder, hide);
                    let bench = bench.restart();
                    bench.move_to(&id.to_string(), root_of(to));
                    assert_eq!(bench.held(from), Vec::<String>::new());
                    bench.unlock(id);
                    assert_eq!(bench.held(to), TREE, "{from:?} to {to:?}");
                }
            }
        }
    }

    #[test]
    fn files_move_into_it_and_out_of_it() {
        let (bench, folder) = Bench::new(ZoneKind::Public);
        let day = bench.folder(ZoneKind::Public, "day");
        let id = bench.protect(&day, false);
        bench.move_to(&bench.folder(ZoneKind::Public, "empty"), &id.to_string());
        assert_eq!(bench.library.zone_of_folder(&bench.folder(ZoneKind::Vault(id), "empty")), ZoneKind::Vault(id));
        bench.move_to(&bench.folder(ZoneKind::Vault(id), "empty"), PUBLIC_ROOT);
        assert!(bench.library.layout.public_dir().join("empty").is_dir());
        bench.move_to(&id.to_string(), PUBLIC_ROOT);
        bench.move_to(&folder, &id.to_string());
        assert_eq!(bench.held(ZoneKind::Public), ["day", "day/b.txt=second", "day/canary-trip", "day/canary-trip/a.txt=first", "empty"]);
        // Not into itself.
        let open = bench.library.open_kinds();
        let inside = bench.folder(ZoneKind::Vault(id), "canary-trip");
        assert!(bench.library.plan_move(&[], &[id.to_string()], &inside, &open).is_err());
    }

    #[test]
    fn it_goes_to_the_trash_and_comes_back_locked() {
        for zone in ZONES {
            for hide in [false, true] {
                let (bench, folder) = Bench::new(zone);
                let id = bench.protect(&folder, hide);
                bench.delete(zone, id);
                assert!(!bench.library.is_zone_open(ZoneKind::Vault(id)));
                assert!(bench.held(zone).is_empty());
                let entry = bench.library.list_trash(zone).unwrap().remove(0);
                assert!(entry.vault && entry.kind == "folder" && entry.items == 0);
                assert_eq!(entry.name, if hide { "" } else { "canary-trip" });
                bench.library.restore_trash(zone, &entry.id).unwrap();
                assert!(bench.node(&id.to_string()).locked);
                bench.unlock(id);
                assert_eq!(bench.held(zone), TREE);
            }
        }
    }

    #[test]
    fn what_was_deleted_inside_it_is_in_the_trash_of_its_zone_while_it_is_open() {
        for zone in ZONES {
            let (bench, folder) = Bench::new(zone);
            let day = bench.protect(&bench.folder(zone, "day"), false);
            let outer = bench.protect(&folder, true);
            let library = &bench.library;
            let vault = ZoneKind::Vault(day);
            let file: String = library.with_zone(vault, |c| Ok(c.query_row("SELECT id FROM items", [], |r| r.get(0))?)).unwrap();
            library.delete_zone_item(vault, &file).unwrap();
            let listed = library.list_trash_across(zone, &library.open_kinds()).unwrap();
            assert_eq!((listed.len(), listed[0].path.as_str(), listed[0].zone), (1, "canary-trip/day", zone));
            let within = library.zone_of_trash(zone, &listed[0].id, &library.open_kinds());
            assert_eq!(within, vault);
            library.restore_trash(within, &listed[0].id).unwrap();
            assert_eq!(bench.held(zone), TREE);
            library.delete_zone_item(vault, &file).unwrap();
            assert_eq!(library.empty_trash_across(zone, &library.open_kinds()).unwrap(), 1);
            library.hide_vault_name(day, true).unwrap();
            bench.delete(ZoneKind::Vault(outer), day);
            let listed = library.list_trash_across(zone, &library.open_kinds()).unwrap();
            assert_eq!((listed[0].name.as_str(), listed[0].path.as_str()), ("", "canary-trip/"), "where it was, and that its name is not told");
            library.close_zone(ZoneKind::Vault(outer));
            assert!(library.list_trash_across(zone, &library.open_kinds()).unwrap().is_empty());
        }
    }

    #[test]
    fn emptying_the_trash_destroys_it_with_those_inside() {
        for zone in ZONES {
            let (bench, folder) = Bench::new(zone);
            bench.protect(&bench.folder(zone, "day"), false);
            let outer = bench.protect(&folder, true);
            bench.delete(zone, outer);
            let left = bench.vaults();
            assert_eq!(left.len(), 2);
            bench.library.empty_trash(zone).unwrap();
            assert!(bench.vaults().is_empty());
            assert!(left.iter().all(|id| !bench.library.layout.zone_dir(&id.to_string()).exists()));
        }
    }

    #[test]
    fn a_folder_made_in_the_explorer_with_its_name_is_another_one() {
        let (bench, folder) = Bench::new(ZoneKind::Public);
        let id = bench.protect(&folder, false);
        let twin = bench.library.layout.public_dir().join("canary-trip");
        fs::create_dir(&twin).unwrap();
        fs::write(twin.join("new.txt"), "new").unwrap();
        bench.library.scan().unwrap();
        bench.library.scan().unwrap();
        let held = bench.held(ZoneKind::Public);
        assert_eq!(held.iter().filter(|line| line.ends_with("new.txt=new")).count(), 1, "{held:?}");
        assert!(held.iter().any(|line| line.ends_with("/day/b.txt=second")));
        assert!(bench.library.with_zone(ZoneKind::Vault(id), |c| Ok(c.query_row("SELECT COUNT(*) FROM items", [], |r| r.get::<_, i64>(0))?)).unwrap() == 2);
    }
}
