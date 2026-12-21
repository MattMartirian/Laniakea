//! The Public zone index. Plain SQLite: the Public zone is unencrypted by
//! design. Schema changes bump `user_version` and add a migration step.

use std::path::Path;

use rusqlite::Connection;

use crate::error::{Error, Result};
use crate::ids::PUBLIC_ROOT;

const SCHEMA_VERSION: i32 = 1;

const SCHEMA_V1: &str = "
CREATE TABLE folders (
    id        TEXT PRIMARY KEY,
    parent_id TEXT REFERENCES folders(id),
    name      TEXT NOT NULL,
    UNIQUE (parent_id, name COLLATE NOCASE)
);
CREATE TABLE items (
    id        TEXT PRIMARY KEY,
    folder_id TEXT NOT NULL REFERENCES folders(id),
    file_name TEXT NOT NULL,
    title     TEXT NOT NULL,
    kind      TEXT NOT NULL,
    size      INTEGER NOT NULL,
    modified  INTEGER NOT NULL,
    added     INTEGER NOT NULL,
    width     INTEGER NOT NULL,
    height    INTEGER NOT NULL,
    hash      TEXT NOT NULL,
    missing   INTEGER NOT NULL DEFAULT 0,
    UNIQUE (folder_id, file_name COLLATE NOCASE)
);
CREATE INDEX items_by_modified ON items (folder_id, modified);
CREATE INDEX items_by_title ON items (folder_id, title COLLATE NOCASE);
CREATE TABLE tags (
    id   INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE
);
CREATE TABLE item_tags (
    item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    tag_id  INTEGER NOT NULL REFERENCES tags(id),
    PRIMARY KEY (item_id, tag_id)
) WITHOUT ROWID;
CREATE INDEX item_tags_by_tag ON item_tags (tag_id);
";

pub fn open(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA temp_store = MEMORY;",
    )?;
    migrate(&conn)?;
    Ok(conn)
}

fn migrate(conn: &Connection) -> Result<()> {
    let version: i32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version > SCHEMA_VERSION {
        return Err(Error::FormatTooNew);
    }
    if version < 1 {
        // A migration is all or nothing (INV-D2).
        conn.execute_batch(&format!(
            "BEGIN;
             {SCHEMA_V1}
             INSERT INTO folders (id, parent_id, name) VALUES ('{PUBLIC_ROOT}', NULL, '');
             PRAGMA user_version = 1;
             COMMIT;"
        ))?;
    }
    Ok(())
}
