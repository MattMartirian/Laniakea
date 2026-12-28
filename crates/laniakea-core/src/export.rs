//! Writing copies of items to a folder outside the library. A copy of an item of a protected zone is readable by
//! anyone who can open that folder: this happens only when the user asks for it.

use std::fs::{self, File, OpenOptions};
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use rusqlite::OptionalExtension;

use crate::error::{Error, Result};
use crate::library::Library;
use crate::model::ZoneKind;
use crate::sealer::Sealer;
use crate::watch::{Check, copy_bytes};
use crate::wipe::wipe_file;

/// Makes a new file in `dir`, with a number when the name is taken. It never opens one that is already there.
fn new_file(dir: &Path, wanted: &str) -> Result<(PathBuf, File)> {
    // The name comes from the index; it must not lead out of the folder the user chose.
    let mut parts = Path::new(wanted).components();
    if !matches!((parts.next(), parts.next()), (Some(Component::Normal(_)), None)) {
        return Err(Error::InvalidName);
    }
    for n in 1..10_000 {
        let path = dir.join(if n == 1 { wanted.to_owned() } else { crate::names::numbered(wanted, n) });
        if path.exists() {
            continue;
        }
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => {}
            Err(err) => return Err(err.into()),
        }
    }
    Err(Error::NameTaken)
}

impl Library {
    /// Bytes the copies of these items take. Items that do not exist count as nothing.
    pub fn export_size(&self, ids: &[String]) -> Result<u64> {
        let mut total = 0u64;
        for id in ids {
            let size = |conn: &rusqlite::Connection| Ok(conn.query_row("SELECT size FROM items WHERE id = ?1", [id], |r| r.get::<_, i64>(0)).optional()?);
            total = total.saturating_add(self.with_index(self.zone_of_item(id), size)?.unwrap_or(0).max(0) as u64);
        }
        Ok(total)
    }

    /// Writes a readable copy of an item into `dir`, under its own name. The item stays as it is, and nothing in
    /// `dir` is written over. The caller has checked that the zone may be used. A copy that `check` stops halfway is
    /// wiped.
    pub fn export_item(&self, zone: ZoneKind, id: &str, dir: &Path, sealer: &dyn Sealer, check: Check) -> Result<()> {
        let name: String = self.with_index(zone, |conn| Ok(conn.query_row("SELECT file_name FROM items WHERE id = ?1", [id], |r| r.get(0))?))?;
        // Both sources are opened before the copy is made, so an item that cannot be read leaves no empty file.
        if zone == ZoneKind::Public {
            let source = self.with_index(zone, |conn| self.item_path(conn, id))?;
            let mut from = File::open(source)?;
            let modified = from.metadata()?.modified()?;
            return write_copy(dir, &name, |to| {
                copy_bytes(&mut from, to, check)?;
                Ok(to.set_modified(modified)?)
            });
        }
        let mut from = self.open_sealed(zone, id, sealer)?;
        write_copy(dir, &name, |to| copy_bytes(&mut from, to, check))
    }
}

/// A copy that could not be finished is wiped: half a readable file is still readable.
fn write_copy(dir: &Path, name: &str, write: impl FnOnce(&mut File) -> Result<()>) -> Result<()> {
    let (path, mut file) = new_file(dir, name)?;
    let written = write(&mut file).and_then(|()| Ok(file.sync_all()?));
    drop(file);
    if let Err(err) = written {
        if wipe_file(&path).is_err() {
            let _ = fs::remove_file(&path);
        }
        return Err(err);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_never_replaces_a_file_and_never_leaves_the_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("out");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("a.txt"), "mine").unwrap();
        fs::create_dir(dir.join("a (2).txt")).unwrap();
        write_copy(&dir, "a.txt", |to| Ok(std::io::Write::write_all(to, b"copy")?)).unwrap();
        assert_eq!(fs::read(dir.join("a.txt")).unwrap(), b"mine");
        assert_eq!(fs::read(dir.join("a (3).txt")).unwrap(), b"copy");
        for name in ["../b.txt", "sub/b.txt", "/b.txt", "..", ""] {
            assert!(matches!(write_copy(&dir, name, |_| Ok(())), Err(Error::InvalidName)), "{name:?}");
        }
        assert!(!tmp.path().join("b.txt").exists());
    }

    #[test]
    fn a_copy_that_fails_halfway_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let failed = write_copy(dir.path(), "a.txt", |to| {
            std::io::Write::write_all(to, b"half")?;
            Err(Error::NoSpace)
        });
        assert!(failed.is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
