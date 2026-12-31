//! Bringing files in, or from one zone to another, as one transaction: all of them arrive or none does.
//!
//! 1. What is about to happen is written down in the index of the zone the files go to (`transfers`). A protected
//!    zone's index is encrypted, so its names and paths are never readable outside it (INV-S5).
//! 2. Every file is copied and its copy verified (INV-D4). Nothing shows in the library yet and no original is touched.
//! 3. One write to the index adds all the files at once and marks the transfer as committed.
//! 4. Public copies are renamed into place, and the originals of a move are deleted.
//!
//! A cut before step 3 is taken back the next time the index opens, and one after it is finished. While a transfer
//! runs there is a folder at the library's root ([`STAGING`]): it is where the copies for Public wait, and it says that
//! something was under way before the zone that knows what is unlocked.

use std::cell::Cell;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{MutexGuard, TryLockError};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::db;
use crate::error::{Error, Result};
use crate::ids;
use crate::import::{hash_asking, keep_modified, millis, now_millis, title_of};
use crate::library::Library;
use crate::media;
use crate::model::{ItemKind, VaultId, ZoneKind};
use crate::names::{check_name, numbered};
use crate::sealed::{pump, write_durably};
use crate::sealer::Sealer;
use crate::watch::{Check, Watch, copy_bytes, copy_file};
use crate::wipe::wipe_file;
use crate::zonemove::{Carried, free_zone_name, insert};
use crate::zones::ZoneRegistry;

/// Where copies for Public wait until all of them are ready.
const STAGING: &str = ".laniakea-transfer";

/// A folder the transfer creates. Parents come before their children.
pub(crate) struct NewFolder {
    /// Position of its parent among the new folders; `None` is the folder the transfer goes to.
    pub parent: Option<usize>,
    pub name: String,
    pub place: Place,
    /// The folder it comes from, deleted by a move once it is empty.
    pub source: FolderSource,
}

/// What a folder becomes where it goes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    New,
    /// The folder the transfer goes to takes its place: only what is in it goes.
    Target,
    /// One with a password of its own goes as it is, and what is in it is not touched. The number is what the index says
    /// of it (`folders.vault`).
    Vault(VaultId, i64),
}

/// Where a folder comes from.
pub(crate) enum FolderSource {
    /// A folder outside the library.
    Disk(PathBuf),
    /// A folder of another zone.
    Zone(ZoneKind, String),
}

/// Where a file comes from.
pub(crate) enum Origin {
    /// A file outside the library.
    Outside(PathBuf),
    /// An item of another zone.
    Item(ZoneKind, String),
}

pub(crate) struct Incoming {
    /// Position of its folder among the new ones; `None` is the folder the transfer goes to.
    pub folder: Option<usize>,
    pub origin: Origin,
    /// In bytes, as it was when the transfer was planned. Only to tell how far it is.
    pub size: u64,
}

pub(crate) struct Order {
    pub zone: ZoneKind,
    pub folder_id: String,
    pub folders: Vec<NewFolder>,
    pub files: Vec<Incoming>,
    /// The originals go once everything has arrived.
    pub moves: bool,
    /// A file that cannot come is left out, instead of calling everything off.
    pub leave_out: bool,
    /// The id the only file has to have: that of the vault made for it (`filevault.rs`).
    pub only_id: Option<String>,
}

impl Order {
    /// Whether a file goes from one protected zone to another. It goes as it is, still encrypted, and only its key is
    /// wrapped again (INV-D6). The key and the file are bound to its id, so it keeps that too.
    pub(crate) fn keeps_sealed(&self, file: &Incoming) -> bool {
        self.zone != ZoneKind::Public && matches!(file.origin, Origin::Item(zone, _) if zone != ZoneKind::Public)
    }

    /// The folders with a password of their own that go along.
    fn vaults(&self) -> Vec<VaultId> {
        let id = |folder: &NewFolder| if let Place::Vault(id, _) = folder.place { Some(id) } else { None };
        self.folders.iter().filter_map(id).collect()
    }

    /// The id each file will have.
    fn new_ids(&self) -> Vec<String> {
        let id = |file: &Incoming| match &file.origin {
            Origin::Item(_, id) if self.keeps_sealed(file) => id.clone(),
            _ => self.only_id.clone().unwrap_or_else(ids::new_id),
        };
        self.files.iter().map(id).collect()
    }
}

/// What became of one file while its copy was made.
pub(crate) enum Step {
    Ready,
    LeftOut(Error),
}

#[derive(Debug, Default)]
pub(crate) struct Done {
    /// The new id of each file, in the order given; `None` for one that was left out.
    pub items: Vec<Option<String>>,
    /// The id of each new folder, in the order given.
    pub folders: Vec<String>,
    /// Originals of a move that could not be deleted. Their copies are in the library.
    pub kept: u64,
}

/// Why a transfer was called off. Everything is as it was before it.
#[derive(Debug)]
pub struct Stopped {
    pub error: Error,
    /// The name of the file that could not come, when it was one file's fault.
    pub file: Option<String>,
}

impl From<Error> for Stopped {
    fn from(error: Error) -> Self {
        Stopped { error, file: None }
    }
}

/// How a transfer that was cut ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CutTransfer {
    /// Taken back: the originals are where they were.
    Cancelled,
    /// Taken back because its zone was locked meanwhile.
    CancelledByLock,
    /// Everything had been copied, so it was finished.
    Completed,
    /// It went to a protected zone: how it ends is known when that zone is unlocked.
    Waiting,
}

/// A copy that is ready to join the library.
struct Ready {
    /// Its position in the order.
    at: usize,
    item: String,
    folder: Option<usize>,
    source: Option<PathBuf>,
    from: Option<(ZoneKind, String)>,
    staged: bool,
    row: Carried,
    wrapped: Option<Vec<u8>>,
}

/// One line of what was written down about a transfer.
struct Line {
    item: String,
    source: Option<PathBuf>,
    from: Option<(ZoneKind, String)>,
    staged: bool,
    size: i64,
    modified: i64,
}

/// Errors that say something about the library and not about the file at hand: the rest would fail as well.
fn stops_everything(err: &Error) -> bool {
    matches!(err, Error::Locked | Error::NoSpace | Error::Database | Error::WorkerUnavailable | Error::Cancelled)
}

/// Whether a file can be read and, when it has to go afterwards, deleted: on Windows, not while another program holds it.
pub(crate) fn check_access(path: &Path, delete: bool) -> Result<()> {
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    if delete {
        use std::os::windows::fs::OpenOptionsExt;
        const GENERIC_READ: u32 = 0x8000_0000;
        const DELETE: u32 = 0x0001_0000;
        options.access_mode(GENERIC_READ | DELETE);
    }
    #[cfg(not(windows))]
    let _ = delete;
    options.open(path)?;
    Ok(())
}

/// Copies a file and returns once its bytes are on the disk and not only in a cache.
pub(crate) fn copy_durably(from: &Path, to: &Path, check: Check) -> Result<()> {
    copy_file(from, to, check)?;
    keep_modified(from, to)?;
    let written = match File::options().write(true).open(to) {
        // The copy of a read-only file is read-only too, and only a file open for writing can be flushed.
        Err(err) if err.kind() == ErrorKind::PermissionDenied => {
            let original = fs::metadata(to)?.permissions();
            let mut writable = original.clone();
            #[allow(clippy::permissions_set_readonly_false)]
            writable.set_readonly(false);
            fs::set_permissions(to, writable)?;
            let file = File::options().write(true).open(to)?;
            fs::set_permissions(to, original)?;
            file
        }
        opened => opened?,
    };
    Ok(written.sync_all()?)
}

/// Gives a sealed file a second name, which takes no time and no space however big it is. A drive that cannot do that
/// gets a copy.
fn link_or_copy(from: &Path, to: &Path, check: Check) -> Result<()> {
    fs::create_dir_all(to.parent().ok_or(Error::Database)?)?;
    match fs::hard_link(from, to) {
        Ok(()) => return Ok(()),
        // A transfer that was cut may have left it.
        Err(err) if err.kind() == ErrorKind::AlreadyExists => fs::remove_file(to)?,
        Err(err) if err.kind() == ErrorKind::NotFound => return Err(err.into()),
        Err(_) => {}
    }
    write_durably(to, |file| copy_bytes(&mut File::open(from)?, file, check))?;
    if hash_asking(from, check)? != hash_asking(to, check)? {
        let _ = fs::remove_file(to);
        return Err(Error::VerifyFailed);
    }
    Ok(())
}

/// Renames, giving a program that is just looking at the file (an antivirus, the indexer) a moment to finish.
pub(crate) fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    for _ in 0..10 {
        match fs::rename(from, to) {
            Err(err) if cfg!(windows) && err.kind() == ErrorKind::PermissionDenied => std::thread::sleep(Duration::from_millis(100)),
            done => return done,
        }
    }
    fs::rename(from, to)
}

/// The name an original has while it is wiped, so one that is cut halfway is never taken for a good file.
fn doomed(source: &Path, item: &str) -> PathBuf {
    source.with_file_name(format!(".{item}.part"))
}

/// Deletes the original of a file that has arrived, if it is still the one that was copied.
fn discard(line: &Line, source: &Path, wipe: bool) -> bool {
    if wipe {
        let doomed = doomed(source, &line.item);
        if doomed.exists() && wipe_file(&doomed).is_err() {
            return false;
        }
    }
    let meta = match fs::metadata(source) {
        Ok(meta) => meta,
        Err(err) => return err.kind() == ErrorKind::NotFound,
    };
    if (meta.len() as i64, millis(meta.modified())) != (line.size, line.modified) {
        return false;
    }
    if !wipe {
        return fs::remove_file(source).is_ok();
    }
    let doomed = doomed(source, &line.item);
    rename(source, &doomed).is_ok() && wipe_file(&doomed).is_ok()
}

fn write_down(conn: &Connection, id: &str, order: &Order, items: &[String]) -> Result<()> {
    conn.execute("INSERT INTO transfers (id, state, moves) VALUES (?1, 'copying', ?2)", params![id, order.moves])?;
    let mut line = conn.prepare("INSERT INTO transfer_files (transfer_id, item_id, source, from_zone, from_item) VALUES (?1, ?2, ?3, ?4, ?5)")?;
    for (file, item) in order.files.iter().zip(items) {
        let (source, zone, from) = match &file.origin {
            Origin::Outside(path) => (Some(path.to_string_lossy()), None, None),
            Origin::Item(zone, from) => (None, Some(zone.name()), Some(from)),
        };
        line.execute(params![id, item, source, zone, from])?;
    }
    Ok(())
}

fn forget(conn: &Connection, id: &str) -> Result<()> {
    for sql in
        ["DELETE FROM transfer_files WHERE transfer_id = ?1", "DELETE FROM transfer_folders WHERE transfer_id = ?1", "DELETE FROM transfers WHERE id = ?1"]
    {
        conn.execute(sql, [id])?;
    }
    Ok(())
}

fn lines(conn: &Connection, id: &str) -> Result<Vec<Line>> {
    let mut stmt = conn.prepare("SELECT item_id, source, from_zone, from_item, staged, size, modified FROM transfer_files WHERE transfer_id = ?1")?;
    let rows = stmt.query_map([id], |r| {
        let zone: Option<String> = r.get(2)?;
        let from: Option<String> = r.get(3)?;
        Ok(Line {
            item: r.get(0)?,
            source: r.get::<_, Option<String>>(1)?.map(PathBuf::from),
            from: zone.as_deref().and_then(ZoneKind::parse).zip(from),
            staged: r.get(4)?,
            size: r.get(5)?,
            modified: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Id and source of the folders a transfer made, parents first.
fn made_folders(conn: &Connection, id: &str) -> Result<Vec<(String, FolderSource)>> {
    let mut stmt = conn.prepare("SELECT folder_id, source, from_zone FROM transfer_folders WHERE transfer_id = ?1 ORDER BY rowid")?;
    let rows = stmt.query_map([id], |r| {
        let source: String = r.get(1)?;
        let zone: Option<String> = r.get(2)?;
        Ok((
            r.get(0)?,
            match zone.as_deref().and_then(ZoneKind::parse) {
                Some(zone) => FolderSource::Zone(zone, source),
                None => FolderSource::Disk(source.into()),
            },
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn free_folder_name(conn: &Connection, parent: &str, wanted: &str, dir: Option<&Path>) -> Result<String> {
    let mut name = wanted.to_owned();
    for n in 2..10_000 {
        let taken: Option<i32> =
            conn.query_row("SELECT 1 FROM folders WHERE parent_id = ?1 AND name = ?2 COLLATE NOCASE", params![parent, name], |r| r.get(0)).optional()?;
        // Public may have a directory the index does not know about yet.
        if taken.is_none() && !dir.is_some_and(|dir| dir.join(&name).exists()) {
            return Ok(name);
        }
        name = format!("{wanted} ({n})");
    }
    Err(Error::NameTaken)
}

impl Library {
    fn staging(&self) -> PathBuf {
        self.layout.root().join(STAGING)
    }

    /// Held by a transfer from start to end: there is one at a time, and no backup is made of half of one.
    pub(crate) fn transfer_turn(&self) -> MutexGuard<'_, ()> {
        self.transfers.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Waits for the turn of a transfer. It can be called off meanwhile: the one before it may be big, or paused.
    fn wait_turn(&self, watch: &dyn Watch<Step>) -> Result<MutexGuard<'_, ()>> {
        loop {
            watch.check()?;
            match self.transfers.try_lock() {
                Ok(turn) => return Ok(turn),
                Err(TryLockError::Poisoned(turn)) => return Ok(turn.into_inner()),
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    }

    /// Carries out an order, telling `watch` as each copy is ready. It can be stopped until everything is copied, and
    /// then nothing has changed.
    pub(crate) fn transfer_all(&self, order: &Order, sealer: &dyn Sealer, watch: &mut dyn Watch<Step>) -> std::result::Result<Done, Stopped> {
        let _turn = self.wait_turn(watch)?;
        self.with_index(order.zone, |conn| Self::require_folder(conn, &order.folder_id))?;
        let id = ids::new_id();
        let items = order.new_ids();
        let copied = self.copy_all(&id, order, &items, sealer, watch).and_then(|ready| {
            watch.settle()?;
            // From here on nothing else changes the files on disk, a scan of Public included.
            let files = self.files_lock();
            // While they are on their way they are inside none, so none takes them along if it is deleted.
            ZoneRegistry::load(&self.layout)?.place_vaults(&self.layout, &order.vaults(), None)?;
            let folders = self.with_index(order.zone, |conn| db::durably(conn, || self.commit(conn, &id, order, &ready)))?;
            if let ZoneKind::Vault(vault) = order.zone {
                self.vault_is_made(vault)?;
            }
            Ok((ready, folders, files))
        });
        let (ready, folders, files) = match copied {
            Ok(copied) => copied,
            Err(stopped) => {
                self.take_back(&id, order.zone, &items);
                self.write_down_places(&order.vaults());
                if matches!(stopped.error, Error::Locked) {
                    self.locked_transfers.lock().unwrap_or_else(|p| p.into_inner()).push(id);
                }
                return Err(stopped);
            }
        };
        self.unsettle();
        let mut done = Done { items: vec![None; items.len()], folders, kept: 0 };
        let stuck = if order.zone == ZoneKind::Public { self.place_or_undo(&id, order, &ready)? } else { Vec::new() };
        drop(files);
        for copy in ready.iter().filter(|copy| !stuck.contains(&copy.item)) {
            done.items[copy.at] = Some(copy.item.clone());
        }
        self.carry_thumbs(order.zone, &ready, sealer);
        // The files have arrived, whatever happens from here on: what is left is finished at the next opening.
        done.kept = self.finish(&id, order.zone).unwrap_or(0);
        self.write_down_places(&order.vaults());
        self.unsettle();
        Ok(done)
    }

    /// Makes every copy, with nothing to show for it yet.
    fn copy_all(
        &self,
        id: &str,
        order: &Order,
        items: &[String],
        sealer: &dyn Sealer,
        watch: &mut dyn Watch<Step>,
    ) -> std::result::Result<Vec<Ready>, Stopped> {
        self.with_index(order.zone, |conn| db::durably(conn, || write_down(conn, id, order, items)))?;
        fs::create_dir_all(self.staging()).map_err(Error::from)?;

        let total = order.files.iter().map(|file| file.size).sum();
        let mut before = 0;
        let mut ready = Vec::with_capacity(items.len());
        for (at, (file, item)) in order.files.iter().zip(items).enumerate() {
            let (passes, read) = (self.passes(order, file), Cell::new(0u64));
            let check = |bytes: u64| {
                read.set(read.get() + bytes);
                watch.at(before + (read.get() / passes).min(file.size), total);
                watch.check()
            };
            let brought = self.bring(order, at, file, item, sealer, &check);
            before += file.size;
            watch.at(before, total);
            match brought {
                Ok(copy) => {
                    ready.push(copy);
                    watch.step(Step::Ready);
                }
                Err(err) if order.leave_out && !stops_everything(&err) => watch.step(Step::LeftOut(err)),
                Err(error) if stops_everything(&error) => return Err(error.into()),
                Err(error) => return Err(Stopped { error, file: self.name_of(&file.origin) }),
            }
        }

        Ok(ready)
    }

    /// Puts what was committed to Public in its place. Returns the files left out because they could not go in; unless
    /// the order allows that, one is enough to take everything back.
    fn place_or_undo(&self, id: &str, order: &Order, ready: &[Ready]) -> std::result::Result<Vec<String>, Stopped> {
        let (stuck, error) = match self.place(id) {
            Ok(stuck) if stuck.is_empty() => return Ok(stuck),
            Ok(stuck) => (stuck, Error::Io(ErrorKind::PermissionDenied)),
            Err(error) => (Vec::new(), error),
        };
        if order.leave_out && !stuck.is_empty() {
            for item in &stuck {
                self.drop_row(item)?;
            }
            return Ok(stuck);
        }
        // Should this fail too, the next opening does it.
        self.undo(id)?;
        let at = ready.iter().find(|copy| stuck.first() == Some(&copy.item)).map(|copy| copy.at);
        Err(Stopped { error, file: at.and_then(|at| self.name_of(&order.files[at].origin)) })
    }

    fn name_of(&self, origin: &Origin) -> Option<String> {
        match origin {
            Origin::Outside(path) => path.file_name().map(|n| n.to_string_lossy().into_owned()),
            Origin::Item(zone, id) => self.with_index(*zone, |conn| Ok(conn.query_row("SELECT file_name FROM items WHERE id = ?1", [id], |r| r.get(0))?)).ok(),
        }
    }

    /// How many times [`Library::bring`] goes through all the bytes of a file, to tell how far it is with it.
    fn passes(&self, order: &Order, file: &Incoming) -> u64 {
        match &file.origin {
            // Its hash, the copy, and the hash of the copy. Without a copy there is only the first.
            Origin::Outside(path) if order.zone == ZoneKind::Public => {
                if self.waits_in_place(order, path) {
                    1
                } else {
                    3
                }
            }
            // The same, when it cannot just be given a second name.
            Origin::Item(..) if order.keeps_sealed(file) => 3,
            // Written, and read back.
            _ => 2,
        }
    }

    /// Whether a file needs no copy: a move inside one drive is a rename, so it waits for the rest where it is.
    fn waits_in_place(&self, order: &Order, path: &Path) -> bool {
        order.moves && crate::importtree::same_volume(path, self.root())
    }

    /// Makes the copy of one file and verifies it.
    fn bring(&self, order: &Order, at: usize, file: &Incoming, item: &str, sealer: &dyn Sealer, check: Check) -> Result<Ready> {
        check(0)?;
        let mut ready =
            Ready { at, item: item.to_owned(), folder: file.folder, source: None, from: None, staged: false, row: Carried::default(), wrapped: None };
        match &file.origin {
            Origin::Item(zone, id) if order.keeps_sealed(file) => {
                ready.row = self.with_index(*zone, |conn| crate::zonemove::meta(conn, id))?;
                let wrapped = self.with_index(*zone, |conn| Self::item_wrapped_key(conn, id))?;
                ready.wrapped = Some(sealer.rewrap(*zone, order.zone, id, &wrapped)?);
                ready.from = Some((*zone, id.clone()));
                let dest = self.layout.zone_data(&self.zone_dir_name(order.zone)?, id);
                link_or_copy(&self.layout.zone_data(&self.zone_dir_name(*zone)?, id), &dest, check)?;
            }
            Origin::Item(zone, id) => {
                ready.row = self.with_index(*zone, |conn| crate::zonemove::meta(conn, id))?;
                let mut from = self.open_item(*zone, id, sealer)?;
                ready.from = Some((*zone, id.clone()));
                let hash;
                if order.zone == ZoneKind::Public {
                    let dest = self.staging().join(item);
                    hash = write_durably(&dest, |file| pump(from.as_mut(), check, |piece| Ok(file.write_all(piece)?)))?;
                    if hash_asking(&dest, check)? != hash {
                        return Err(Error::VerifyFailed);
                    }
                    ready.staged = true;
                } else {
                    let wrapped;
                    (wrapped, hash) = self.seal_verified(order.zone, item, from.as_mut(), sealer, check)?;
                    ready.wrapped = Some(wrapped);
                }
                // One found by a scan has no hash yet.
                if ready.row.hash.is_empty() {
                    ready.row.hash = hash;
                } else if ready.row.hash != hash {
                    self.drop_copy(order.zone, item);
                    return Err(Error::VerifyFailed);
                }
            }
            Origin::Outside(path) => {
                check_access(path, order.moves)?;
                let before = fs::metadata(path)?;
                let name = check_name(&path.file_name().ok_or(Error::InvalidName)?.to_string_lossy())?;
                let row = &mut ready.row;
                (row.size, row.modified, row.added) = (before.len() as i64, millis(before.modified()), now_millis());
                row.title = title_of(&name);
                row.file_name = name;
                let (kind, size) = media::classify(path, self.decoder.as_ref())?;
                if order.zone == ZoneKind::Public {
                    row.hash = hash_asking(path, check)?;
                    if !self.waits_in_place(order, path) {
                        let dest = self.staging().join(item);
                        copy_durably(path, &dest, check)?;
                        if hash_asking(&dest, check)? != row.hash {
                            return Err(Error::VerifyFailed);
                        }
                        ready.staged = true;
                    }
                } else {
                    let wrapped;
                    (wrapped, row.hash) = self.seal_verified(order.zone, item, &mut File::open(path)?, sealer, check)?;
                    ready.wrapped = Some(wrapped);
                }
                (row.kind, row.width, row.height) = (kind.as_str().to_owned(), i64::from(size.0), i64::from(size.1));
                // One that was written to meanwhile may have been copied half old, half new.
                let after = fs::metadata(path)?;
                if (after.len(), after.modified().ok()) != (before.len(), before.modified().ok()) {
                    self.drop_copy(order.zone, item);
                    return Err(Error::VerifyFailed);
                }
                ready.source = Some(path.clone());
            }
        }
        Ok(ready)
    }

    /// Deletes the copy of a file that turned out not to be good.
    fn drop_copy(&self, zone: ZoneKind, item: &str) {
        let copy = match zone {
            ZoneKind::Public => self.staging().join(item),
            _ => match self.zone_dir_name(zone) {
                Ok(dir) => self.layout.zone_data(&dir, item),
                Err(_) => return,
            },
        };
        let _ = fs::remove_file(copy);
    }

    /// A video's picture was drawn by the player, maybe from a moment the user chose, so it goes along instead of being
    /// made again. A sealed one goes as it is, like its file. Nothing is lost if it cannot.
    fn carry_thumbs(&self, zone: ZoneKind, ready: &[Ready], sealer: &dyn Sealer) {
        for copy in ready {
            if let Some((from, id)) = copy.from.as_ref().filter(|(from, id)| *from != ZoneKind::Public && *id == copy.item)
                && let (Ok(old), Ok(new)) = (self.zone_dir_name(*from), self.zone_dir_name(zone))
            {
                let _ = link_or_copy(&self.layout.zone_thumb(&old, id), &self.layout.zone_thumb(&new, id), &|_| Ok(()));
            }
        }
        for copy in ready.iter().filter(|copy| copy.row.kind == ItemKind::Video.as_str()) {
            if let Some((from, id)) = copy.from.as_ref().filter(|(_, id)| *id != copy.item)
                && let Ok(picture) = self.read_thumb(*from, id, sealer)
            {
                let _ = self.write_thumb(zone, &copy.item, &picture, sealer);
            }
        }
    }

    /// Adds every folder and file to the index, inside the caller's transaction. Returns the ids of the folders.
    fn commit(&self, conn: &Connection, id: &str, order: &Order, ready: &[Ready]) -> Result<Vec<String>> {
        Self::require_folder(conn, &order.folder_id)?;
        let public = order.zone == ZoneKind::Public;
        let mut made: Vec<String> = Vec::with_capacity(order.folders.len());
        for folder in &order.folders {
            let parent = folder.parent.map_or(order.folder_id.as_str(), |at| made[at].as_str());
            let folder_id = match folder.place {
                Place::New => ids::new_id(),
                Place::Target => order.folder_id.clone(),
                Place::Vault(id, _) => id.to_string(),
            };
            if folder.place != Place::Target {
                if let FolderSource::Zone(ZoneKind::Vault(own), root) = &folder.source
                    && *root == own.to_string()
                {
                    // Its password goes away, and the folder that is made here takes the name of the one it had.
                    conn.execute("UPDATE folders SET name = id WHERE id = ?1 AND vault > 0", [root])?;
                }
                let dir = if public { Some(self.folder_dir(conn, parent)?) } else { None };
                let name = free_folder_name(conn, parent, &folder.name, dir.as_deref())?;
                let vault = if let Place::Vault(_, flag) = folder.place { flag } else { 0 };
                conn.execute("INSERT INTO folders (id, parent_id, name, vault) VALUES (?1, ?2, ?3, ?4)", params![folder_id, parent, name, vault])?;
            }
            let (source, zone) = match &folder.source {
                FolderSource::Disk(path) => (path.to_string_lossy(), None),
                FolderSource::Zone(zone, id) => (id.as_str().into(), Some(zone.name())),
            };
            conn.execute(
                "INSERT INTO transfer_folders (transfer_id, folder_id, source, from_zone) VALUES (?1, ?2, ?3, ?4)",
                params![id, folder_id, source, zone],
            )?;
            made.push(folder_id);
        }
        for copy in ready {
            let folder = copy.folder.map_or(order.folder_id.as_str(), |at| made[at].as_str());
            let name = if public {
                Self::free_file_name(conn, folder, &self.folder_dir(conn, folder)?, &copy.row.file_name)?
            } else {
                free_zone_name(conn, folder, &copy.row.file_name)?
            };
            insert(conn, &copy.item, folder, &name, &copy.row, copy.wrapped.as_deref())?;
            // The title of a new file is its name, with the number it may have got.
            if copy.from.is_none() && name != copy.row.file_name {
                conn.execute("UPDATE items SET title = ?1 WHERE id = ?2", params![title_of(&name), copy.item])?;
            }
            conn.execute(
                "UPDATE transfer_files SET staged = ?3, size = ?4, modified = ?5 WHERE transfer_id = ?1 AND item_id = ?2",
                params![id, copy.item, copy.staged, copy.row.size, copy.row.modified],
            )?;
        }
        // One that was left out has nothing to finish, and its original stays.
        conn.execute("DELETE FROM transfer_files WHERE transfer_id = ?1 AND NOT EXISTS (SELECT 1 FROM items WHERE id = item_id)", [id])?;
        conn.execute("UPDATE transfers SET state = 'committed' WHERE id = ?1", [id])?;
        Ok(made)
    }

    fn public_path(&self, item: &str) -> Result<PathBuf> {
        self.item_path(&self.db(), item)
    }

    /// Puts the files of a committed transfer to Public where the index says they are. Returns the ones that could not go.
    fn place(&self, id: &str) -> Result<Vec<String>> {
        let (folders, files) = self.with_index(ZoneKind::Public, |conn| Ok((made_folders(conn, id)?, lines(conn, id)?)))?;
        for (folder, _) in &folders {
            let conn = self.db();
            // One with a password of its own has no directory in Public.
            if !conn.query_row("SELECT vault > 0 FROM folders WHERE id = ?1", [folder], |r| r.get(0))? {
                fs::create_dir_all(self.folder_dir(&conn, folder)?)?;
            }
        }
        let mut stuck = Vec::new();
        for line in &files {
            let waiting = if line.staged { self.staging().join(&line.item) } else { line.source.clone().unwrap_or_default() };
            let mut dest = match self.public_path(&line.item) {
                Ok(dest) => dest,
                Err(Error::NotFound) => continue,
                Err(err) => return Err(err),
            };
            if !waiting.is_file() {
                // It has gone in already, unless somebody took the original away.
                if !dest.is_file() {
                    stuck.push(line.item.clone());
                }
                continue;
            }
            if dest.exists() {
                // Somebody put a file with that name there since. It is not replaced.
                dest = self.rename_row(&line.item)?;
            }
            let moved = match rename(&waiting, &dest) {
                // Another drive mounted in a folder of this one: there it takes a copy after all.
                Err(err) if err.kind() == ErrorKind::CrossesDevices => {
                    let partial = doomed(&dest, &line.item);
                    copy_durably(&waiting, &partial, &|_| Ok(())).is_ok() && fs::rename(&partial, &dest).is_ok() && fs::remove_file(&waiting).is_ok()
                }
                done => done.is_ok(),
            };
            if !moved {
                stuck.push(line.item.clone());
            }
        }
        Ok(stuck)
    }

    /// Gives an item whose name was taken on disk another one. Returns its new path.
    fn rename_row(&self, item: &str) -> Result<PathBuf> {
        let conn = self.db();
        let (folder, name): (String, String) =
            conn.query_row("SELECT folder_id, file_name FROM items WHERE id = ?1", [item], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let dir = self.folder_dir(&conn, &folder)?;
        let name = Self::free_file_name(&conn, &folder, &dir, &numbered(&name, 2))?;
        conn.execute("UPDATE items SET file_name = ?1, title = ?2 WHERE id = ?3", params![name, title_of(&name), item])?;
        Ok(dir.join(name))
    }

    fn drop_row(&self, item: &str) -> Result<()> {
        let conn = self.db();
        conn.execute("DELETE FROM items WHERE id = ?1", [item])?;
        conn.execute("DELETE FROM transfer_files WHERE item_id = ?1", [item])?;
        Ok(())
    }

    /// Deletes the originals of a move and forgets the transfer. Returns how many could not be deleted.
    ///
    /// Fails, leaving the transfer written down, while the zone an item came from is locked.
    fn finish(&self, id: &str, zone: ZoneKind) -> Result<u64> {
        let (moves, folders, files) = self.with_index(zone, |conn| {
            let moves: bool = conn.query_row("SELECT moves FROM transfers WHERE id = ?1", [id], |r| r.get(0))?;
            Ok((moves, made_folders(conn, id)?, lines(conn, id)?))
        })?;
        let mut kept = 0;
        if moves {
            for line in &files {
                let gone = match (&line.from, &line.source) {
                    (Some((from, item)), _) => match self.take_out(*from, item, zone) {
                        Err(Error::Locked) => return Err(Error::Locked),
                        done => done.is_ok(),
                    },
                    (None, Some(source)) if line.staged || zone != ZoneKind::Public => discard(line, source, zone != ZoneKind::Public),
                    _ => true,
                };
                kept += u64::from(!gone);
            }
            // Parents were made before their children, so backwards each one is seen once its own are gone. A folder
            // that still holds something is not removed.
            for (_, source) in folders.iter().rev() {
                match source {
                    FolderSource::Disk(path) => drop(fs::remove_dir(path)),
                    FolderSource::Zone(from, folder) => match self.remove_emptied(*from, folder) {
                        Err(Error::Locked) => return Err(Error::Locked),
                        done => kept += u64::from(done.is_err()),
                    },
                }
            }
            let left_public = |from: &ZoneKind| *from == ZoneKind::Public;
            if files.iter().any(|line| line.from.as_ref().is_some_and(|(from, _)| left_public(from)))
                || folders.iter().any(|(_, source)| matches!(source, FolderSource::Zone(from, _) if left_public(from)))
            {
                // The journal of the Public index still holds the rows that left it; it is emptied at once.
                self.with_index(ZoneKind::Public, db::flush)?;
            }
        }
        self.close_staging();
        self.with_index(zone, |conn| db::durably(conn, || forget(conn, id)))?;
        // What was written down must not stay readable in the journal of the index either.
        self.with_index(zone, db::flush)?;
        Ok(kept)
    }

    /// Deletes an item that has arrived in another zone, `to`.
    fn take_out(&self, from: ZoneKind, item: &str, to: ZoneKind) -> Result<()> {
        let tags = match self.with_index(from, |conn| crate::zonemove::meta(conn, item)) {
            Ok(row) => row.tags,
            // Already done, before a cut.
            Err(Error::NotFound) => return Ok(()),
            Err(err) => return Err(err),
        };
        self.remove_carried(from, item)?;
        // A tag the file was the last to use would still tell what it was about.
        if from.is_more_visible_than(to) {
            self.with_index(from, |conn| Self::forget_unused_tags(conn, &tags))?;
        }
        Ok(())
    }

    /// Removes the sign that a transfer is under way. Copies nobody will ask for go with it.
    fn close_staging(&self) {
        let _ = fs::remove_dir_all(self.staging());
    }

    /// Takes back a transfer that was not committed. If its zone is locked by now, the note stays in its index and goes the
    /// next time it opens.
    fn take_back(&self, id: &str, zone: ZoneKind, items: &[String]) {
        if zone != ZoneKind::Public
            && let Ok(dir) = self.zone_dir_name(zone)
        {
            for item in items {
                let copy = self.layout.zone_data(&dir, item);
                let _ = fs::remove_file(copy.with_extension("part"));
                let _ = fs::remove_file(copy);
            }
        }
        self.close_staging();
        let _ = self.with_index(zone, |conn| {
            db::durably(conn, || forget(conn, id))?;
            db::flush(conn)
        });
    }

    /// Takes back a transfer to Public that was committed, when a file refused to go in. No original has been deleted
    /// at that point: they were renamed at most.
    fn undo(&self, id: &str) -> Result<()> {
        self.with_index(ZoneKind::Public, |conn| {
            db::durably(conn, || Ok(conn.execute("UPDATE transfers SET state = 'undoing' WHERE id = ?1", [id]).map(|_| ())?))
        })?;
        let (folders, files) = self.with_index(ZoneKind::Public, |conn| Ok((made_folders(conn, id)?, lines(conn, id)?)))?;
        for line in &files {
            let Ok(dest) = self.public_path(&line.item) else { continue };
            match &line.source {
                Some(source) if !line.staged => {
                    if dest.is_file() && !source.exists() {
                        rename(&dest, source)?;
                    }
                }
                _ => {
                    // Only what came from here: the name may have been taken by somebody else's file.
                    if dest.is_file() && !self.staging().join(&line.item).exists() {
                        fs::remove_file(&dest)?;
                    }
                }
            }
        }
        for (folder, _) in folders.iter().rev() {
            let dir = self.folder_dir(&self.db(), folder);
            let _ = dir.map(fs::remove_dir);
        }
        self.close_staging();
        self.with_index(ZoneKind::Public, |conn| {
            db::durably(conn, || {
                for line in &files {
                    conn.execute("DELETE FROM items WHERE id = ?1", [&line.item])?;
                }
                for (folder, _) in folders.iter().rev() {
                    conn.execute("DELETE FROM folders WHERE id = ?1", [folder])?;
                }
                forget(conn, id)
            })
        })
    }

    /// Finishes or takes back what a cut left in the index of `zone`, which has just opened.
    pub(crate) fn recover_transfers(&self, zone: ZoneKind) -> Result<()> {
        // A backup or another transfer is under way: the next opening does it.
        let Ok(_turn) = self.transfers.try_lock() else { return Ok(()) };
        for zone in [ZoneKind::Public].into_iter().chain(self.open_kinds()) {
            self.recover_zone(zone)?;
        }
        if zone == ZoneKind::Public {
            // The sign is still there, and it was not Public's.
            if self.staging().is_dir() {
                self.note(ZoneKind::Public, CutTransfer::Waiting);
            }
        } else if ZoneRegistry::load(&self.layout)?.protected().all(|zone| self.is_zone_open(zone)) {
            // Every zone has been asked, so nothing is waiting any more.
            self.close_staging();
        }
        Ok(())
    }

    fn recover_zone(&self, zone: ZoneKind) -> Result<()> {
        let found: Vec<(String, String)> = self.with_index(zone, |conn| {
            let mut stmt = conn.prepare("SELECT id, state FROM transfers")?;
            Ok(stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
        })?;
        for (id, state) in found {
            match state.as_str() {
                "committed" => {
                    if zone == ZoneKind::Public {
                        let _files = self.files_lock();
                        for item in self.place(&id)? {
                            self.drop_row(&item)?;
                        }
                    }
                    match self.finish(&id, zone) {
                        // It waits for the zone its files came from.
                        Err(Error::Locked) => continue,
                        done => done?,
                    };
                    self.note(zone, CutTransfer::Completed);
                }
                "undoing" => {
                    let _files = self.files_lock();
                    self.undo(&id)?;
                    self.note(zone, CutTransfer::Cancelled);
                }
                _ => {
                    let items: Vec<String> = self.with_index(zone, |conn| Ok(lines(conn, &id)?.into_iter().map(|l| l.item).collect()))?;
                    self.take_back(&id, zone, &items);
                    let mut locked = self.locked_transfers.lock().unwrap_or_else(|p| p.into_inner());
                    let by_lock = locked.contains(&id);
                    locked.retain(|l| *l != id);
                    drop(locked);
                    self.note(zone, if by_lock { CutTransfer::CancelledByLock } else { CutTransfer::Cancelled });
                }
            }
        }
        Ok(())
    }

    /// Runs a transfer up to the commit, as if the app was closed right after it.
    #[cfg(test)]
    pub(crate) fn cut_after_commit(&self, order: &Order, sealer: &dyn Sealer) {
        let items = order.new_ids();
        let ready = self.copy_all("cut", order, &items, sealer, &mut |_| {}).unwrap();
        self.with_index(order.zone, |conn| db::durably(conn, || self.commit(conn, "cut", order, &ready))).unwrap();
    }

    /// One that was making a folder with a password was cut, and what it had made is gone.
    pub(crate) fn transfer_was_cancelled(&self) {
        self.close_staging();
        self.note(ZoneKind::Public, CutTransfer::Cancelled);
    }

    fn note(&self, zone: ZoneKind, what: CutTransfer) {
        self.cut_transfers.lock().unwrap_or_else(|p| p.into_inner()).push((zone, what));
    }

    /// How the transfers that were cut ended, each told once. `open` are the protected zones the caller may know about.
    pub fn take_cut_transfers(&self, open: &[ZoneKind]) -> Vec<CutTransfer> {
        let mut all = self.cut_transfers.lock().unwrap_or_else(|p| p.into_inner());
        let (told, later): (Vec<_>, Vec<_>) = all.drain(..).partition(|(zone, _)| *zone == ZoneKind::Public || open.contains(zone));
        *all = later;
        told.into_iter().map(|(_, what)| what).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::ids::root_of;
    use crate::model::ImportMode;
    use crate::sealer::testing::FakeSealer;

    const KEY: [u8; 32] = [1; 32];
    const ZONES: [ZoneKind; 2] = [ZoneKind::Public, ZoneKind::Private];

    struct Bench {
        dir: tempfile::TempDir,
        sealer: FakeSealer,
    }

    impl Bench {
        /// A library with a Private zone, and outside it a folder `Trip` with files in it and under it.
        fn new() -> Bench {
            let bench = Bench { dir: tempfile::tempdir().unwrap(), sealer: FakeSealer(Mutex::new(0)) };
            fs::create_dir_all(bench.trip().join("day")).unwrap();
            for (name, text) in [("a.txt", "first"), ("day/b.txt", "second"), ("day/c.txt", "third")] {
                fs::write(bench.trip().join(name), text).unwrap();
            }
            let library = bench.open();
            ZoneRegistry::load(&library.layout).unwrap().add(&library.layout, ZoneKind::Private).unwrap();
            bench
        }

        fn trip(&self) -> PathBuf {
            self.dir.path().join("Trip")
        }

        fn open(&self) -> Library {
            Library::open_with(&self.dir.path().join("library"), Box::new(crate::InProcessDecoder)).unwrap()
        }

        fn unlocked(&self) -> Library {
            let library = self.open();
            library.open_zone(ZoneKind::Private, &KEY).unwrap_or(());
            library
        }

        fn originals(&self) -> usize {
            files(&self.trip()).len()
        }

        fn order(&self, library: &Library, zone: ZoneKind, moves: bool) -> Order {
            let mut order = Order { zone, folder_id: root_of(zone).into(), folders: Vec::new(), files: Vec::new(), moves, leave_out: false, only_id: None };
            assert!(library.root().is_dir());
            order.folders.push(NewFolder { parent: None, name: "Trip".into(), source: FolderSource::Disk(self.trip()), place: Place::New });
            order.folders.push(NewFolder { parent: Some(0), name: "day".into(), source: FolderSource::Disk(self.trip().join("day")), place: Place::New });
            for (folder, name) in [(0, "a.txt"), (1, "day/b.txt"), (1, "day/c.txt")] {
                order.files.push(Incoming { folder: Some(folder), origin: Origin::Outside(self.trip().join(name)), size: 5 });
            }
            order
        }

        /// Runs a transfer up to the commit, as if the app was closed right after it.
        fn cut(&self, library: &Library, order: &Order, committed: bool) -> (String, Vec<Ready>) {
            let items = order.new_ids();
            let ready = library.copy_all("t1", order, &items, &self.sealer, &mut |_| {}).unwrap();
            if committed {
                library.with_index(order.zone, |conn| db::durably(conn, || library.commit(conn, "t1", order, &ready))).unwrap();
            }
            ("t1".into(), ready)
        }

        /// What the zone holds, as sorted `name=content`.
        fn held(&self, library: &Library, zone: ZoneKind) -> Vec<String> {
            let ids: Vec<(String, String)> = library
                .with_index(zone, |conn| {
                    let mut stmt = conn.prepare("SELECT id, file_name FROM items")?;
                    Ok(stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
                })
                .unwrap();
            let read = |id: &str| match zone {
                ZoneKind::Public => fs::read(library.public_path(id).unwrap()).unwrap(),
                _ => library.open_zone_item(zone, id, &self.sealer).unwrap().to_vec(),
            };
            let mut out: Vec<String> = ids.iter().map(|(id, name)| format!("{name}={}", String::from_utf8(read(id)).unwrap())).collect();
            out.sort();
            out
        }

        /// Nothing of a transfer is left: no note, no copy without an entry, no staging folder.
        fn assert_clean(&self, library: &Library, zone: ZoneKind) {
            let count = |sql: &str| library.with_index(zone, |conn| Ok(conn.query_row(sql, [], |r| r.get::<_, i64>(0))?)).unwrap();
            for table in ["transfers", "transfer_files", "transfer_folders"] {
                assert_eq!(count(&format!("SELECT count(*) FROM {table}")), 0, "{table}");
            }
            assert!(!library.staging().exists());
            let stored = match zone {
                ZoneKind::Public => files(&library.layout.public_dir()),
                _ => files(&library.layout.zone_dir(&library.zone_dir_name(zone).unwrap()).join("data")),
            };
            assert_eq!(stored.len() as i64, count("SELECT count(*) FROM items"), "{stored:?}");
            if zone == ZoneKind::Public {
                let report = library.scan().unwrap();
                assert_eq!((report.items_added, report.folders_added, report.missing), (0, 0, 0));
            }
        }
    }

    fn files(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for entry in fs::read_dir(dir).into_iter().flatten() {
            let path = entry.unwrap().path();
            if path.is_dir() { out.extend(files(&path)) } else { out.push(path) }
        }
        out
    }

    const ALL: [&str; 3] = ["a.txt=first", "b.txt=second", "c.txt=third"];

    #[test]
    fn a_transfer_brings_everything_and_leaves_nothing_behind() {
        for zone in ZONES {
            for moves in [false, true] {
                let bench = Bench::new();
                let library = bench.unlocked();
                let done = library.transfer_all(&bench.order(&library, zone, moves), &bench.sealer, &mut |_| {}).unwrap();
                assert_eq!((done.items.iter().flatten().count(), done.kept), (3, 0));
                assert_eq!(bench.held(&library, zone), ALL, "{zone:?}");
                assert_eq!((bench.originals(), bench.trip().exists()), if moves { (0, false) } else { (3, true) });
                bench.assert_clean(&library, zone);
                assert!(library.take_cut_transfers(&[zone]).is_empty());
            }
        }
    }

    #[test]
    fn one_cut_before_the_end_of_the_copies_is_taken_back() {
        for zone in ZONES {
            let bench = Bench::new();
            let library = bench.unlocked();
            bench.cut(&library, &bench.order(&library, zone, true), false);
            drop(library);

            let library = bench.open();
            if zone != ZoneKind::Public {
                // Nobody can tell yet, and what is said does not name the zone.
                assert_eq!(library.take_cut_transfers(&[]), [CutTransfer::Waiting]);
                library.open_zone(zone, &KEY).unwrap();
                assert!(library.take_cut_transfers(&[]).is_empty(), "only told to who has the zone open");
            }
            assert_eq!(library.take_cut_transfers(&[zone]), [CutTransfer::Cancelled]);
            assert!(library.take_cut_transfers(&[zone]).is_empty(), "told once");
            assert_eq!(bench.originals(), 3);
            assert!(bench.held(&library, zone).is_empty());
            bench.assert_clean(&library, zone);
        }
    }

    #[test]
    fn one_cut_after_the_commit_is_finished() {
        for zone in ZONES {
            let bench = Bench::new();
            let library = bench.unlocked();
            let (id, ready) = bench.cut(&library, &bench.order(&library, zone, true), true);
            // Cut halfway through what follows: a file already in place, or an original half wiped.
            if zone == ZoneKind::Public {
                fs::create_dir_all(library.root().join("Public/Trip/day")).unwrap();
                fs::rename(bench.trip().join("a.txt"), library.public_path(&ready[0].item).unwrap()).unwrap();
            } else {
                let doomed = doomed(&bench.trip().join("a.txt"), &ready[0].item);
                fs::rename(bench.trip().join("a.txt"), &doomed).unwrap();
                fs::write(&doomed, "\0\0rst").unwrap();
            }
            assert_eq!(id, "t1");
            drop(library);

            let library = bench.unlocked();
            assert!(library.take_cut_transfers(&[zone]).contains(&CutTransfer::Completed));
            assert_eq!(bench.held(&library, zone), ALL);
            assert!(!bench.trip().exists());
            bench.assert_clean(&library, zone);
        }
    }

    #[test]
    fn an_original_that_changed_after_its_copy_is_not_deleted() {
        let bench = Bench::new();
        let library = bench.unlocked();
        bench.cut(&library, &bench.order(&library, ZoneKind::Private, true), true);
        drop(library);
        fs::write(bench.trip().join("a.txt"), "written since").unwrap();
        let library = bench.unlocked();
        assert_eq!(bench.held(&library, ZoneKind::Private), ALL);
        assert_eq!(fs::read_to_string(bench.trip().join("a.txt")).unwrap(), "written since");
        assert_eq!(bench.originals(), 1);
    }

    #[test]
    fn a_file_that_cannot_come_calls_everything_off_unless_it_may_be_left_out() {
        for zone in ZONES {
            let bench = Bench::new();
            let library = bench.unlocked();
            let mut order = bench.order(&library, zone, true);
            order.files.push(Incoming { folder: None, origin: Origin::Outside(bench.dir.path().join("gone.txt")), size: 5 });
            let stopped = library.transfer_all(&order, &bench.sealer, &mut |_| {}).unwrap_err();
            assert_eq!(stopped.file.as_deref(), Some("gone.txt"));
            assert_eq!(bench.originals(), 3);
            assert!(bench.held(&library, zone).is_empty());
            bench.assert_clean(&library, zone);

            order.leave_out = true;
            let done = library.transfer_all(&order, &bench.sealer, &mut |_| {}).unwrap();
            assert_eq!((done.items.iter().flatten().count(), &done.items[3]), (3, &None));
            assert_eq!(bench.held(&library, zone), ALL);
            bench.assert_clean(&library, zone);
        }
    }

    #[test]
    fn a_file_that_vanishes_after_the_commit_takes_the_rest_back_out() {
        for undone in [true, false] {
            let bench = Bench::new();
            let library = bench.unlocked();
            let mut order = bench.order(&library, ZoneKind::Public, true);
            order.leave_out = !undone;
            let (id, ready) = bench.cut(&library, &order, true);
            fs::remove_file(bench.trip().join("day/c.txt")).unwrap();
            let placed = library.place_or_undo(&id, &order, &ready);
            if undone {
                assert_eq!(placed.unwrap_err().file.as_deref(), Some("c.txt"));
                assert_eq!(bench.originals(), 2, "what had gone in is back");
                assert!(bench.held(&library, ZoneKind::Public).is_empty());
            } else {
                assert_eq!(placed.unwrap(), [ready[2].item.clone()]);
                library.finish(&id, ZoneKind::Public).unwrap();
                assert_eq!(bench.held(&library, ZoneKind::Public), ALL[..2]);
            }
            bench.assert_clean(&library, ZoneKind::Public);
        }
    }

    #[test]
    fn a_name_taken_meanwhile_is_not_replaced() {
        let bench = Bench::new();
        let library = bench.unlocked();
        bench.cut(&library, &bench.order(&library, ZoneKind::Public, false), true);
        fs::create_dir_all(library.root().join("Public/Trip")).unwrap();
        fs::write(library.root().join("Public/Trip/a.txt"), "somebody else's").unwrap();
        drop(library);
        let library = bench.open();
        assert_eq!(fs::read_to_string(library.root().join("Public/Trip/a.txt")).unwrap(), "somebody else's");
        assert!(bench.held(&library, ZoneKind::Public).contains(&"a (2).txt=first".to_string()));
    }

    #[test]
    fn locking_the_zone_calls_the_transfer_off() {
        let bench = Bench::new();
        let library = bench.unlocked();
        let order = bench.order(&library, ZoneKind::Private, true);
        let stopped = library.transfer_all(&order, &bench.sealer, &mut |_| library.close_zone(ZoneKind::Private)).unwrap_err();
        assert!(matches!(stopped.error, Error::Locked));
        assert_eq!(bench.originals(), 3);
        library.open_zone(ZoneKind::Private, &KEY).unwrap();
        assert_eq!(library.take_cut_transfers(&[ZoneKind::Private]), [CutTransfer::CancelledByLock]);
        bench.assert_clean(&library, ZoneKind::Private);
    }

    /// Lets a transfer ask this many times, and calls it off the next one.
    struct Patience {
        left: std::cell::Cell<usize>,
        settled: bool,
    }

    impl Watch<Step> for Patience {
        fn step(&mut self, _: Step) {}

        fn check(&self) -> Result<()> {
            assert!(!self.settled, "nothing is asked once it is final");
            self.left.set(self.left.get().checked_sub(1).ok_or(Error::Cancelled)?);
            Ok(())
        }

        fn settle(&mut self) -> Result<()> {
            self.check()?;
            self.settled = true;
            Ok(())
        }
    }

    #[test]
    fn a_transfer_can_be_called_off_wherever_it_is_until_it_is_final() {
        for zone in [ZoneKind::Public, ZoneKind::Private] {
            for leave_out in [false, true] {
                let bench = Bench::new();
                let library = bench.unlocked();
                let mut points = 0;
                loop {
                    let mut order = bench.order(&library, zone, true);
                    order.leave_out = leave_out;
                    let mut watch = Patience { left: points.into(), settled: false };
                    match library.transfer_all(&order, &bench.sealer, &mut watch) {
                        Ok(_) => break,
                        Err(stopped) => assert!(matches!(stopped.error, Error::Cancelled), "{:?}", stopped.error),
                    }
                    assert_eq!(bench.originals(), 3);
                    assert!(bench.held(&library, zone).is_empty());
                    bench.assert_clean(&library, zone);
                    points += 1;
                }
                assert!(points > 6, "it asks also in the middle of each file: {points}");
                assert_eq!((bench.held(&library, zone).len(), bench.originals()), (3, 0));
                assert_eq!(library.take_cut_transfers(&[zone]), [], "the user did it, so there is nothing to tell");
            }
        }
    }

    /// Keeps all it is told about how far a transfer is.
    #[derive(Default)]
    struct Progress(std::cell::RefCell<Vec<(u64, u64)>>);

    impl Watch<Step> for Progress {
        fn step(&mut self, _: Step) {}

        fn at(&self, done: u64, total: u64) {
            self.0.borrow_mut().push((done, total));
        }
    }

    #[test]
    fn how_far_a_big_file_is_is_told_while_it_is_copied() {
        const SIZE: u64 = 9_000_000;
        for zone in ZONES {
            for moves in [false, true] {
                let bench = Bench::new();
                let library = bench.unlocked();
                let big = bench.dir.path().join("big.bin");
                fs::write(&big, vec![7; SIZE as usize]).unwrap();
                let files = vec![Incoming { folder: None, origin: Origin::Outside(big), size: SIZE }];
                let order = Order { zone, folder_id: root_of(zone).into(), folders: Vec::new(), files, moves, leave_out: false, only_id: None };
                let mut progress = Progress::default();
                library.transfer_all(&order, &bench.sealer, &mut progress).unwrap();
                let told = progress.0.into_inner();
                assert!(told.iter().all(|(_, total)| *total == SIZE));
                assert!(told.is_sorted_by_key(|(done, _)| *done), "it never goes back");
                let halfway = told.iter().filter(|(done, _)| (SIZE / 10..SIZE * 9 / 10).contains(done)).count();
                assert!(halfway >= 5, "{zone:?}, moves: {moves}: {halfway}");
                assert_eq!(told.last(), Some(&(SIZE, SIZE)));
            }
        }
    }

    #[test]
    fn a_transfer_that_waits_for_another_one_can_be_called_off() {
        let bench = Bench::new();
        let library = bench.unlocked();
        let _other = library.transfer_turn();
        let mut watch = Patience { left: 2.into(), settled: false };
        let stopped = library.transfer_all(&bench.order(&library, ZoneKind::Public, true), &bench.sealer, &mut watch).unwrap_err();
        assert!(matches!(stopped.error, Error::Cancelled));
    }

    #[test]
    fn a_move_between_zones_that_was_cut_is_finished_or_taken_back_whole() {
        for (from, to) in [(ZoneKind::Public, ZoneKind::Private), (ZoneKind::Private, ZoneKind::Public)] {
            for committed in [true, false] {
                let bench = Bench::new();
                let library = bench.unlocked();
                let paths: Vec<PathBuf> = ["a.txt", "day/b.txt", "day/c.txt"].iter().map(|n| bench.trip().join(n)).collect();
                library.import_files(root_of(from), &paths, ImportMode::Copy, &bench.sealer).unwrap();
                let ids: Vec<String> = library
                    .with_index(from, |conn| Ok(conn.prepare("SELECT id FROM items")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))
                    .unwrap();
                library.tag_items_across(&ids, &["secret".into()], &[ZoneKind::Private]).unwrap();
                let files = ids.iter().map(|id| Incoming { folder: None, origin: Origin::Item(from, id.clone()), size: 5 }).collect();
                let order = Order { zone: to, folder_id: root_of(to).into(), folders: Vec::new(), files, moves: true, leave_out: false, only_id: None };
                bench.cut(&library, &order, committed);
                drop(library);

                let library = bench.unlocked();
                let (full, empty) = if committed { (to, from) } else { (from, to) };
                assert_eq!(bench.held(&library, full), ALL, "{from:?} to {to:?}, committed: {committed}");
                assert!(bench.held(&library, empty).is_empty());
                bench.assert_clean(&library, from);
                bench.assert_clean(&library, to);
                if committed && to == ZoneKind::Private {
                    let left: i64 = library.db().query_row("SELECT count(*) FROM tags", [], |r| r.get(0)).unwrap();
                    assert_eq!(left, 0, "the tag would still tell what the files were about");
                }
            }
        }
    }
}
