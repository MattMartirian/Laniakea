//! A library on disk: its layout plus the Public zone index.
//!
//! Every method is blocking (disk and SQLite). Callers in async code run them
//! on a blocking thread. The database lock is never held during file copies
//! or image decoding.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use rusqlite::{Connection, OptionalExtension, params};

use crate::db;
use crate::decoder::Decoder;
use crate::error::{Error, Result};
use crate::ids::{self, PUBLIC_ROOT};
use crate::layout::Layout;

/// The UI's id for "above every zone".
pub const ROOT: &str = "root";

pub struct Library {
    pub(crate) layout: Layout,
    conn: Mutex<Connection>,
    /// Serializes changes to files on disk (imports, moves), so two of them
    /// never pick the same free name.
    files: Mutex<()>,
    /// Held by the one transfer under way (`transfer.rs`).
    pub(crate) transfers: Mutex<()>,
    /// Transfers called off because their zone was locked, whose note is still in its index.
    pub(crate) locked_transfers: Mutex<Vec<String>>,
    /// How transfers that were cut ended, until the user is told, and the zone they went to.
    pub(crate) cut_transfers: Mutex<Vec<(crate::model::ZoneKind, crate::transfer::CutTransfer)>>,
    /// Decodes untrusted images: the media worker, or a stand-in in tests.
    pub(crate) decoder: Box<dyn Decoder>,
    /// Views whose every entry already has a stored place in the manual order
    /// (`reorder.rs`), as (view, whether it was settled with subfolder items).
    /// Anything that adds an entry to a view clears it.
    settled: Mutex<std::collections::HashSet<(String, bool)>>,
    /// Encrypted indexes of the protected zones that are open. A locked zone has no entry, so there is
    /// nothing to read (INV-S1, S5).
    pub(crate) zones: std::sync::RwLock<std::collections::HashMap<crate::model::ZoneKind, Mutex<Connection>>>,
}

impl Library {
    /// Opens the library in `root`, creating it if the folder is new or empty.
    pub fn open(root: &Path) -> Result<Self> {
        Self::open_with(root, Box::new(laniakea_worker::client::WorkerPool::discover()))
    }

    /// Like [`Library::open`], with the given decoder instead of the media worker.
    pub fn open_with(root: &Path, decoder: Box<dyn Decoder>) -> Result<Self> {
        crate::backup::recover(root)?;
        let library = Self::open_as_is(root, decoder)?;
        if library.discard_unmade_vaults().unwrap_or(false) {
            library.transfer_was_cancelled();
        }
        if let Ok(zones) = crate::zones::ZoneRegistry::load(&library.layout) {
            zones.mark_unindexed(&library.layout);
        }
        // One that cannot be finished now does not keep the library closed: it is tried again next time.
        let _ = library.recover_transfers(crate::model::ZoneKind::Public);
        let _ = library.clear_leftovers(crate::model::ZoneKind::Public);
        Ok(library)
    }

    /// Opens what is there, without finishing a swap: for the swap itself.
    pub(crate) fn open_in_place(root: &Path) -> Result<Self> {
        Self::open_as_is(root, Box::new(laniakea_worker::client::WorkerPool::discover()))
    }

    fn open_as_is(root: &Path, decoder: Box<dyn Decoder>) -> Result<Self> {
        let layout = Layout::new(root);
        layout.prepare()?;
        let conn = db::open(&layout.public_db())?;
        Ok(Self {
            layout,
            conn: Mutex::new(conn),
            files: Mutex::new(()),
            transfers: Mutex::new(()),
            locked_transfers: Default::default(),
            cut_transfers: Default::default(),
            decoder,
            settled: Mutex::new(Default::default()),
            zones: Default::default(),
        })
    }

    /// Something was added that no view has placed yet.
    pub(crate) fn unsettle(&self) {
        self.settled.lock().unwrap_or_else(|p| p.into_inner()).clear();
    }

    pub(crate) fn is_settled(&self, view_id: &str, deep: bool) -> bool {
        let set = self.settled.lock().unwrap_or_else(|p| p.into_inner());
        set.contains(&(view_id.to_owned(), true)) || (!deep && set.contains(&(view_id.to_owned(), false)))
    }

    pub(crate) fn mark_settled(&self, view_id: &str, deep: bool) {
        self.settled.lock().unwrap_or_else(|p| p.into_inner()).insert((view_id.to_owned(), deep));
    }

    pub fn root(&self) -> &Path {
        self.layout.root()
    }

    pub(crate) fn db(&self) -> MutexGuard<'_, Connection> {
        // A panic while holding the lock leaves SQLite consistent (every
        // write is one statement or one transaction), so keep going.
        self.conn.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn files_lock(&self) -> MutexGuard<'_, ()> {
        self.files.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Whether nothing is moving, adding or deleting files right now, a backup included.
    pub(crate) fn files_are_free(&self) -> bool {
        !matches!(self.files.try_lock(), Err(std::sync::TryLockError::WouldBlock))
    }

    /// Checks the id's shape and that the folder exists.
    pub(crate) fn require_folder(conn: &Connection, id: &str) -> Result<()> {
        // A zone root is a legal folder id here; in the Public index it simply is not found.
        if !ids::is_valid_id(id) && !ids::is_zone_root(id) {
            return Err(Error::NotFound);
        }
        let found: Option<i32> = conn.query_row("SELECT 1 FROM folders WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        found.map(|_| ()).ok_or(Error::NotFound)
    }

    /// Folder names from the zone root down to `id` (empty for the root).
    pub(crate) fn folder_names(conn: &Connection, id: &str) -> Result<Vec<String>> {
        let mut names = Vec::new();
        let mut current = id.to_owned();
        // Bounded walk: a corrupted parent chain must not loop forever.
        for _ in 0..4096 {
            let (parent, name): (Option<String>, String) =
                conn.query_row("SELECT parent_id, name FROM folders WHERE id = ?1", [&current], |r| Ok((r.get(0)?, r.get(1)?)))?;
            match parent {
                None => {
                    names.reverse();
                    return Ok(names);
                }
                Some(parent) => {
                    names.push(name);
                    current = parent;
                }
            }
        }
        Err(Error::Database)
    }

    /// Real directory of a Public folder.
    pub(crate) fn folder_dir(&self, conn: &Connection, id: &str) -> Result<PathBuf> {
        let mut dir = self.layout.public_dir();
        for name in Self::folder_names(conn, id)? {
            dir.push(name);
        }
        Ok(dir)
    }

    /// Path of an item's file and the file name stored for it.
    pub(crate) fn item_path(&self, conn: &Connection, id: &str) -> Result<PathBuf> {
        if !ids::is_valid_id(id) || id == PUBLIC_ROOT {
            return Err(Error::NotFound);
        }
        let (folder, file): (String, String) = conn.query_row("SELECT folder_id, file_name FROM items WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(self.folder_dir(conn, &folder)?.join(file))
    }

    /// Where a file of Public is on the disk, or the directory of one of its folders. What has a password of its own is
    /// not there, nor is what somebody deleted from outside.
    pub fn place_in_public(&self, id: &str, folder: bool) -> Result<PathBuf> {
        let conn = self.db();
        let path = if folder {
            let vault: bool = conn.query_row("SELECT vault > 0 FROM folders WHERE id = ?1", [id], |r| r.get(0))?;
            if vault {
                return Err(Error::NotFound);
            }
            self.folder_dir(&conn, id)?
        } else {
            self.item_path(&conn, id)?
        };
        let there = if folder { path.is_dir() } else { path.is_file() };
        if there { Ok(path) } else { Err(Error::NotFound) }
    }

    /// A file name not used on disk nor in the index of `folder_id`.
    pub(crate) fn free_file_name(conn: &Connection, folder_id: &str, dir: &Path, wanted: &str) -> Result<String> {
        let taken = |name: &str| -> Result<bool> {
            let in_db: Option<i32> = conn
                .query_row("SELECT 1 FROM items WHERE folder_id = ?1 AND file_name = ?2 COLLATE NOCASE", params![folder_id, name], |r| r.get(0))
                .optional()?;
            Ok(in_db.is_some() || dir.join(name).exists())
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
}
