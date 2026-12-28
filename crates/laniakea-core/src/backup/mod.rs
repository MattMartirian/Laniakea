//! Backup and restore of a library (docs/backup.md).
//!
//! Protected zones are copied as they lie on the disk, encrypted, so they need not be open. Nothing here is encrypted:
//! the caller gives a writer that does it, and must never let this stream reach a disk as it is.

mod format;
mod merge;
mod replace;
mod restore;
#[cfg(test)]
mod tests;

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::MutexGuard;

pub use format::{BackupInfo, BackupParts, ZoneParts};
pub use merge::{MergePlan, Merged};
pub(crate) use replace::recover;
pub use replace::{discard_incoming, incoming_dir, replace_library};
pub use restore::{Settings, can_restore_into, check_backup, read_backup_info, restore_backup};

use crate::error::{Error, Result};
use crate::import::{millis, now_millis};
use crate::library::Library;
use crate::model::ZoneKind;
use crate::names::is_partial;
use crate::wipe::wipe_file;
use crate::zones::{ZoneEntry, ZoneRegistry};
use format::Writer;

/// Told of every block of bytes that went through; answering an error, such as [`Error::Cancelled`], stops the work.
pub type Watch<'a> = dyn FnMut(u64) -> Result<()> + 'a;

/// A file to copy: where it is, and what it is called in the backup.
struct Source {
    file: PathBuf,
    path: String,
}

/// A backup about to be written. While it exists no file of the library can be moved, added or deleted, so nothing can
/// slip from one zone to another between the two being copied. Listing and viewing go on.
pub struct Backup<'a> {
    library: &'a Library,
    _files: MutexGuard<'a, ()>,
    /// A transfer would be copied half done, with the note that says how to finish it.
    _turn: MutexGuard<'a, ()>,
    parts: BackupParts,
    registry: ZoneRegistry,
    /// Private and Hidden if they were picked, and every folder with a password of its own: while they are locked nobody
    /// can say which zone one is in, so they always go. Without its zone one is of no use, and shows nothing.
    zones: Vec<ZoneEntry>,
    /// Copies of the indexes as they were at the start. Wiped when this is dropped: the Public one has readable names.
    snapshots: Vec<Source>,
}

impl Drop for Backup<'_> {
    fn drop(&mut self) {
        for snapshot in &self.snapshots {
            let _ = wipe_file(&snapshot.file);
        }
    }
}

/// How the copy of an index is named, beside the index. [`remove_snapshot`] finds one that a crash left behind.
const SNAPSHOT: &str = ".backup-copy";

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Clears the copy of an index that a backup cut by a crash left beside it.
pub(crate) fn remove_snapshot(index: &Path) {
    for left in [with_suffix(index, SNAPSHOT), with_suffix(index, &format!("-wal{SNAPSHOT}"))] {
        let _ = wipe_file(&left);
    }
}

impl Library {
    /// Gets a backup ready: holds the files still and copies the indexes. Zones must not open or close meanwhile; from
    /// then on they may.
    pub fn begin_backup(&self, parts: BackupParts) -> Result<Backup<'_>> {
        let parts = parts.normalized();
        let turn = self.transfer_turn();
        let files = self.files_lock();
        let registry = ZoneRegistry::load(&self.layout)?;
        let picked = |kind| match kind {
            ZoneKind::Public => false,
            ZoneKind::Vault(_) => parts.has_library(),
            ZoneKind::Private => parts.private.structure,
            ZoneKind::Hidden => parts.hidden.structure,
        };
        let zones: Vec<ZoneEntry> = registry
            .entries()
            .iter()
            .cloned()
            .chain(registry.vaults().map(|id| ZoneEntry { kind: ZoneKind::Vault(id), dir: id.to_string() }))
            .filter(|z| picked(z.kind))
            .collect();
        let mut backup = Backup { library: self, _turn: turn, _files: files, parts, registry, zones: zones.clone(), snapshots: Vec::new() };
        if parts.public.structure {
            backup.snapshot(ZoneKind::Public, &self.layout.public_db(), "index/public.db")?;
        }
        for zone in &zones {
            backup.snapshot(zone.kind, &self.layout.zone_index(&zone.dir), &format!("{}/index.db", zone.dir))?;
        }
        Ok(backup)
    }
}

impl Backup<'_> {
    fn snapshot(&mut self, kind: ZoneKind, index: &Path, path: &str) -> Result<()> {
        let mut copy = |suffix: &str| -> Result<()> {
            let from = with_suffix(index, suffix);
            let to = with_suffix(index, &format!("{suffix}{SNAPSHOT}"));
            self.snapshots.push(Source { file: to.clone(), path: format!("{path}{suffix}") });
            fs::copy(from, to)?;
            Ok(())
        };
        if kind == ZoneKind::Public || self.library.is_zone_open(kind) {
            // Held while copying, so no write lands halfway; the journal is emptied into the file first.
            return self.library.with_index(kind, |conn| {
                crate::db::flush(conn)?;
                copy("")
            });
        }
        // A closed index is a file at rest. One that was never opened does not exist yet, and one cut by a crash has a
        // journal that belongs to it.
        for suffix in ["", "-wal"] {
            if with_suffix(index, suffix).is_file() {
                copy(suffix)?;
            }
        }
        Ok(())
    }

    /// Visits everything picked: folders with `None`, files with where they are.
    fn walk(&self, visit: &mut dyn FnMut(&str, Option<&Path>) -> Result<()>) -> Result<()> {
        let layout = &self.library.layout;
        let root = layout.root();
        if !self.parts.has_library() {
            return Ok(());
        }
        for name in ["laniakea.json", "master.hdr", "master.hdr.bak"] {
            let file = root.join(name);
            if file.is_file() {
                visit(name, Some(&file))?;
            }
        }
        if self.parts.public.structure {
            tree(&root.join("index").join("thumbs"), "index/thumbs", true, visit)?;
            // Empty folders are part of the structure too. Without the files, only the folders go.
            tree(&layout.public_dir(), "Public", self.parts.public.files, visit)?;
        }
        if self.parts.public.files {
            tree(&root.join("trash"), "trash", true, visit)?;
        }
        for zone in &self.zones {
            let dir = layout.zone_dir(&zone.dir);
            let files = match zone.kind {
                ZoneKind::Private => self.parts.private.files,
                ZoneKind::Hidden => self.parts.hidden.files,
                _ => self.parts.public.files || self.parts.private.files || self.parts.hidden.files,
            };
            visit(&zone.dir, None)?;
            for name in ["zone.hdr", "zone.hdr.bak"] {
                let file = dir.join(name);
                if file.is_file() {
                    visit(&format!("{}/{name}", zone.dir), Some(&file))?;
                }
            }
            tree(&dir.join("thumbs"), &format!("{}/thumbs", zone.dir), true, visit)?;
            if files {
                tree(&dir.join("data"), &format!("{}/data", zone.dir), true, visit)?;
                tree(&dir.join("trash"), &format!("{}/trash", zone.dir), true, visit)?;
            }
        }
        for snapshot in &self.snapshots {
            visit(&snapshot.path, Some(&snapshot.file))?;
        }
        Ok(())
    }

    /// Counts what there is to copy.
    pub fn measure(&self) -> Result<BackupInfo> {
        let (mut files, mut bytes) = (0, 0);
        self.walk(&mut |_, file| {
            if let Some(meta) = file.and_then(|f| fs::metadata(f).ok()) {
                files += 1;
                bytes += meta.len();
            }
            Ok(())
        })?;
        Ok(BackupInfo { version: format::VERSION, parts: self.parts, created: now_millis(), files, bytes })
    }

    /// Writes the backup: `info` from [`Backup::measure`], and the settings files the caller wants in it.
    ///
    /// Returns the files that could not be read whole, by their path in the library. If there is any the backup is not a
    /// good one, and it does not open: whoever restored it would lose them without knowing.
    pub fn write(&self, info: &BackupInfo, settings: &[(&str, &[u8])], out: &mut dyn Write, watch: &mut Watch) -> Result<Vec<String>> {
        let mut out = Writer(out);
        out.info(info)?;
        if self.parts.settings {
            for (name, bytes) in settings {
                out.setting(name, bytes)?;
            }
        }
        let (mut files, mut bytes, mut failed) = (0u64, 0u64, Vec::new());
        if self.parts.has_library() {
            // Only the zones that are in the backup, so a restored library does not look for the others.
            let zones: Vec<ZoneEntry> = self.zones.iter().filter(|zone| !matches!(zone.kind, ZoneKind::Vault(_))).cloned().collect();
            let list = self.registry.file_of(&zones, true);
            bytes += list.len() as u64;
            files += 1;
            out.file("zones.json", info.created, &mut list.as_slice(), watch)?;
        }
        self.walk(&mut |path, file| {
            let Some(file) = file else { return out.folder(path) };
            let opened = File::open(file).and_then(|f| Ok((f.metadata()?, f)));
            let Ok((meta, mut source)) = opened else {
                failed.push(path.to_owned());
                return Ok(());
            };
            let mut size = 0;
            let whole = out.file(path, millis(meta.modified()), &mut source as &mut dyn Read, &mut |n| {
                size += n;
                watch(n)
            })?;
            files += 1;
            bytes += size;
            // Public files can be changed from the Explorer while they are read; half of one and half of another is neither.
            let changed = fs::metadata(file).map_or(true, |now| now.len() != size || now.modified().ok() != meta.modified().ok());
            if !whole || changed {
                failed.push(path.to_owned());
            }
            Ok(())
        })?;
        out.end(files, bytes)?;
        Ok(failed)
    }
}

/// Visits a folder and everything under it, in order. Links are not followed: they may lead out of the library.
fn tree(dir: &Path, path: &str, files: bool, visit: &mut dyn FnMut(&str, Option<&Path>) -> Result<()>) -> Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    visit(path, None)?;
    let mut entries = fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let kind = entry.file_type()?;
        // A name that is not text cannot be written down, and leaving it out in silence would be a lie.
        let name = entry.file_name().into_string().map_err(|_| Error::InvalidName)?;
        let inner = format!("{path}/{name}");
        if kind.is_dir() {
            tree(&entry.path(), &inner, files, visit)?;
        } else if kind.is_file() && files && !is_partial(&name) {
            visit(&inner, Some(&entry.path()))?;
        }
    }
    Ok(())
}
