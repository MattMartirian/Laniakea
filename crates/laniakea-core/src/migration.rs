//! The verified copy an index gets before a migration (INV-D2).
//!
//! Each migration step is already all or nothing. This covers the whole way from the old version to the current one: if
//! any step fails, or the result does not look right, the index goes back to exactly what it was.
//!
//! The copy only lives while the migration runs. The Public index names files in the clear, and a copy left behind
//! would keep the names of files that later move to a protected zone (INV-S5), so it is overwritten when it goes.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::db::flush;
use crate::error::{Error, Result};
use crate::import::hash_file;
use crate::wipe::wipe_file;

fn beside(index: &Path, suffix: &str) -> PathBuf {
    let mut name = index.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Where the copy waits: the index's own name plus this, in the same folder.
fn copy_of(index: &Path) -> PathBuf {
    beside(index, ".before-migration")
}

fn remove_if_there(path: &Path, remove: impl Fn(&Path) -> io::Result<()>) -> io::Result<()> {
    match remove(path) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

/// SQLite's own check that the pages of the index make sense.
fn check(conn: &Connection) -> Result<()> {
    let answer: String = conn.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
    if answer == "ok" { Ok(()) } else { Err(Error::Database) }
}

/// No migration adds or drops a folder or an item, so these must come out as they went in.
fn counts(conn: &Connection) -> Result<(i64, i64)> {
    Ok(conn.query_row("SELECT (SELECT count(*) FROM folders), (SELECT count(*) FROM items)", [], |r| Ok((r.get(0)?, r.get(1)?)))?)
}

/// Copies the index and reads the copy back. An encrypted index is copied as it is, still encrypted.
fn take_copy(conn: &Connection, index: &Path) -> Result<PathBuf> {
    // A damaged index is not migrated, and does not replace the copy an interrupted migration may have left.
    check(conn)?;
    // Everything committed has to be in the file itself, not in the journal beside it.
    flush(conn)?;
    let (copy, partial) = (copy_of(index), beside(index, ".before-migration.part"));
    let written = fs::copy(index, &partial).and_then(|_| fs::OpenOptions::new().write(true).open(&partial)?.sync_all());
    let done = written.map_err(Error::from).and_then(|()| {
        if hash_file(index)? != hash_file(&partial)? {
            return Err(Error::VerifyFailed);
        }
        remove_if_there(&copy, wipe_file)?;
        Ok(fs::rename(&partial, &copy)?)
    });
    if let Err(err) = done {
        let _ = remove_if_there(&partial, wipe_file);
        return Err(err);
    }
    Ok(copy)
}

/// Runs `migrate` on an index that is about to change version. It ends on the new version, or as it was with an error.
pub(crate) fn with_copy(conn: Connection, index: &Path, migrate: impl FnOnce(&Connection) -> Result<()>) -> Result<Connection> {
    let before = counts(&conn)?;
    let copy = take_copy(&conn, index)?;
    let done = migrate(&conn).and_then(|()| check(&conn)).and_then(|()| if counts(&conn)? == before { Ok(()) } else { Err(Error::VerifyFailed) });
    if let Err(err) = done {
        // Closed first: the file cannot be replaced under an open connection, and its journal belongs to the failed try.
        drop(conn);
        for journal in ["-wal", "-shm"] {
            remove_if_there(&beside(index, journal), wipe_file)?;
        }
        fs::rename(&copy, index)?;
        return Err(err);
    }
    remove_leftover(index);
    Ok(conn)
}

/// Clears the copy of a finished migration. Called on every opening too, in case the app was closed right before it.
pub(crate) fn remove_leftover(index: &Path) {
    for left in [copy_of(index), beside(index, ".before-migration.part")] {
        let _ = remove_if_there(&left, wipe_file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index(dir: &Path) -> (PathBuf, Connection) {
        let path = dir.join("index.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE folders (id TEXT); CREATE TABLE items (id TEXT);
             INSERT INTO folders VALUES ('canary-folder'); INSERT INTO items VALUES ('a'), ('b');",
        )
        .unwrap();
        (path, conn)
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    #[test]
    fn the_copy_is_there_while_migrating_and_gone_afterwards() {
        let dir = tempfile::tempdir().unwrap();
        let (path, conn) = index(dir.path());
        let conn = with_copy(conn, &path, |conn| {
            assert_eq!(counts(&Connection::open(copy_of(&path)).unwrap()).unwrap(), (1, 2));
            Ok(conn.execute_batch("ALTER TABLE items ADD COLUMN extra TEXT")?)
        })
        .unwrap();
        assert!(conn.prepare("SELECT extra FROM items").is_ok());
        drop(conn);
        assert_eq!(names(dir.path()), ["index.db"]);
    }

    #[test]
    fn a_step_that_fails_after_others_worked_leaves_the_index_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let (path, conn) = index(dir.path());
        flush(&conn).unwrap();
        let before = hash_file(&path).unwrap();
        let failed = with_copy(conn, &path, |conn| {
            conn.execute_batch("ALTER TABLE items ADD COLUMN extra TEXT")?;
            Err(Error::Database)
        });
        assert!(failed.is_err());
        assert_eq!(hash_file(&path).unwrap(), before);
        assert_eq!(names(dir.path()), ["index.db"]);
    }

    #[test]
    fn a_migration_that_loses_an_item_is_taken_back() {
        let dir = tempfile::tempdir().unwrap();
        let (path, conn) = index(dir.path());
        let lost = with_copy(conn, &path, |conn| Ok(conn.execute_batch("DELETE FROM items WHERE id = 'a'")?));
        assert!(matches!(lost, Err(Error::VerifyFailed)));
        assert_eq!(counts(&Connection::open(&path).unwrap()).unwrap(), (1, 2));
    }

    #[test]
    fn a_copy_that_cannot_be_made_stops_the_migration_before_it_starts() {
        let dir = tempfile::tempdir().unwrap();
        let (path, conn) = index(dir.path());
        // A folder in the way of the copy.
        fs::create_dir(beside(&path, ".before-migration.part")).unwrap();
        let mut ran = false;
        let stopped = with_copy(conn, &path, |_| {
            ran = true;
            Ok(())
        });
        assert!(stopped.is_err() && !ran);
        assert_eq!(counts(&Connection::open(&path).unwrap()).unwrap(), (1, 2));
    }
}
