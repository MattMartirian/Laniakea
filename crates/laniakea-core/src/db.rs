//! Zone indexes. The Public zone's is plain SQLite, unencrypted by design; a protected zone's is SQLCipher,
//! opened with a raw key from the key guardian. Same schema either way. Schema changes bump `user_version`
//! and add a migration step.

use std::path::Path;

use rusqlite::Connection;

use crate::error::{Error, Result};
use crate::ids::PUBLIC_ROOT;

const SCHEMA_VERSION: i32 = 22;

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

/// The app's own trash (GDD 5.6): what was deleted, from where and when.
/// The files themselves wait under `trash/<id>/` until purged.
const SCHEMA_V2: &str = "
CREATE TABLE trash (
    id        TEXT PRIMARY KEY,
    kind      TEXT NOT NULL,
    name      TEXT NOT NULL,
    folder_id TEXT,
    deleted   INTEGER NOT NULL
);
";

/// Sort order and view mode chosen per folder (see views.rs). No foreign
/// key: the library root has no row in `folders`.
const SCHEMA_V3: &str = "
CREATE TABLE folder_views (
    folder_id TEXT PRIMARY KEY,
    sort      TEXT,
    mode      TEXT
);
";

/// Whether a folder's choice also holds for the folders under it.
const SCHEMA_V4: &str = "
ALTER TABLE folder_views ADD COLUMN sort_below INTEGER NOT NULL DEFAULT 0;
ALTER TABLE folder_views ADD COLUMN mode_below INTEGER NOT NULL DEFAULT 0;
";

/// Sorting the whole zone at once, for the root listing.
const SCHEMA_V5: &str = "
CREATE INDEX items_all_by_modified ON items (modified);
CREATE INDEX items_all_by_title ON items (title COLLATE NOCASE);
CREATE INDEX items_all_by_size ON items (size);
";

/// Where a folder lists its subfolders among its items.
const SCHEMA_V6: &str = "
ALTER TABLE folder_views ADD COLUMN folders TEXT;
ALTER TABLE folder_views ADD COLUMN folders_below INTEGER NOT NULL DEFAULT 0;
";

/// The user's own order inside a folder: NULL until they place the item.
const SCHEMA_V8: &str = "
ALTER TABLE items ADD COLUMN position INTEGER;
CREATE INDEX items_by_position ON items (folder_id, position);
";

/// The user's own order, per view: each folder (or the root) keeps its own
/// order of what it shows, so the same item can sit differently in a folder
/// and in a parent that lists its subfolders' items. The old per-item
/// position becomes the order of the item's own folder.
const SCHEMA_V9: &str = "
CREATE TABLE view_order (
    view_id  TEXT NOT NULL,
    item_id  TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    PRIMARY KEY (view_id, item_id)
) WITHOUT ROWID;
CREATE INDEX view_order_by_item ON view_order (item_id);
INSERT INTO view_order (view_id, item_id, position)
    SELECT folder_id, id, position FROM items WHERE position IS NOT NULL;
";

/// Folders take part in a view's manual order too, in the same sequence as
/// the items (the position space is shared), so they can sit among the files.
const SCHEMA_V10: &str = "
CREATE TABLE view_folder_order (
    view_id   TEXT NOT NULL,
    folder_id TEXT NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
    position  INTEGER NOT NULL,
    PRIMARY KEY (view_id, folder_id)
) WITHOUT ROWID;
CREATE INDEX view_folder_order_by_folder ON view_folder_order (folder_id);
";

/// Pages of the manual order read the stored positions through these, in
/// order, instead of sorting the whole view.
const SCHEMA_V11: &str = "
CREATE INDEX view_order_by_position ON view_order (view_id, position);
CREATE INDEX view_folder_order_by_position ON view_folder_order (view_id, position);
";

/// Tags the user manages: names are unique ignoring case, a tag has a colour and
/// the time of its last change, and `kept` marks one that is not to be asked
/// about when it has no files (made empty on purpose, or kept when asked).
const SCHEMA_V12: &str = "
ALTER TABLE tags ADD COLUMN color TEXT;
ALTER TABLE tags ADD COLUMN updated INTEGER NOT NULL DEFAULT 0;
ALTER TABLE tags ADD COLUMN kept INTEGER NOT NULL DEFAULT 0;
CREATE UNIQUE INDEX tags_by_name ON tags (name COLLATE NOCASE);
";

/// Whether a folder lists the items of its subfolders too.
const SCHEMA_V7: &str = "
ALTER TABLE folder_views ADD COLUMN subitems TEXT;
ALTER TABLE folder_views ADD COLUMN subitems_below INTEGER NOT NULL DEFAULT 0;
";

pub fn open(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    finish_open(conn, PUBLIC_ROOT)
}

/// Opens a protected zone's encrypted index with its 32-byte raw key (docs/crypto-format.md section 4).
/// A wrong key and a file that is not an index give the same [`Error::Locked`].
pub fn open_zone(path: &Path, key: &[u8], root_id: &str) -> Result<Connection> {
    let Ok(key): std::result::Result<&[u8; 32], _> = key.try_into() else {
        return Err(Error::InvalidRequest);
    };
    let conn = Connection::open(path)?;
    // Nothing may be logged, written to a temporary file or left readable after a delete (INV-S5, INV-S15).
    conn.execute_batch("PRAGMA cipher_log_level = NONE;")?;
    let mut literal = zeroize::Zeroizing::new(String::from("PRAGMA key = \"x'"));
    // Digit by digit, so no short-lived copy of the key's text is left outside the wiped string.
    for byte in key {
        for nibble in [byte >> 4, byte & 15] {
            literal.push(char::from_digit(u32::from(nibble), 16).expect("a nibble"));
        }
    }
    literal.push_str("'\";");
    conn.execute_batch(&literal)?;
    drop(literal);
    conn.execute_batch("PRAGMA temp_store = MEMORY; PRAGMA secure_delete = ON;")?;
    // The first read is where a wrong key shows.
    if conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0)).is_err() {
        return Err(Error::Locked);
    }
    finish_open(conn, root_id)
}

fn finish_open(conn: Connection, root_id: &str) -> Result<Connection> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA temp_store = MEMORY;",
    )?;
    migrate(&conn, root_id)?;
    Ok(conn)
}

fn normalize_tag_names(conn: &Connection) -> Result<()> {
    let tags: Vec<(i64, String)> = {
        let mut stmt = conn.prepare("SELECT id, name FROM tags")?;
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?
    };
    for (id, name) in tags {
        let wanted = crate::tags::normalize_tag(&name);
        if wanted == name || wanted.is_empty() {
            continue;
        }
        let other: Option<i64> =
            conn.query_row("SELECT id FROM tags WHERE name = ?1 COLLATE NOCASE AND id != ?2", rusqlite::params![wanted, id], |r| r.get(0)).ok();
        match other {
            Some(other) => {
                conn.execute(
                    "INSERT OR IGNORE INTO item_tags (item_id, tag_id) SELECT item_id, ?2 FROM item_tags WHERE tag_id = ?1",
                    rusqlite::params![id, other],
                )?;
                conn.execute("DELETE FROM item_tags WHERE tag_id = ?1", [id])?;
                conn.execute("DELETE FROM tags WHERE id = ?1", [id])?;
            }
            None => {
                conn.execute("UPDATE tags SET name = ?1 WHERE id = ?2", rusqlite::params![wanted, id])?;
            }
        }
    }
    Ok(())
}

fn migrate(conn: &Connection, root_id: &str) -> Result<()> {
    let version: i32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version > SCHEMA_VERSION {
        return Err(Error::FormatTooNew);
    }
    if version < 1 {
        // A migration is all or nothing (INV-D2).
        conn.execute_batch(&format!(
            "BEGIN;
             {SCHEMA_V1}
             INSERT INTO folders (id, parent_id, name) VALUES ('{root_id}', NULL, '');
             PRAGMA user_version = 1;
             COMMIT;"
        ))?;
    }
    if version < 2 {
        conn.execute_batch(&format!("BEGIN; {SCHEMA_V2} PRAGMA user_version = 2; COMMIT;"))?;
    }
    if version < 3 {
        conn.execute_batch(&format!("BEGIN; {SCHEMA_V3} PRAGMA user_version = 3; COMMIT;"))?;
    }
    if version < 4 {
        conn.execute_batch(&format!("BEGIN; {SCHEMA_V4} PRAGMA user_version = 4; COMMIT;"))?;
    }
    if version < 5 {
        conn.execute_batch(&format!("BEGIN; {SCHEMA_V5} PRAGMA user_version = 5; COMMIT;"))?;
    }
    if version < 6 {
        conn.execute_batch(&format!("BEGIN; {SCHEMA_V6} PRAGMA user_version = 6; COMMIT;"))?;
    }
    if version < 7 {
        conn.execute_batch(&format!("BEGIN; {SCHEMA_V7} PRAGMA user_version = 7; COMMIT;"))?;
    }
    if version < 8 {
        conn.execute_batch(&format!("BEGIN; {SCHEMA_V8} PRAGMA user_version = 8; COMMIT;"))?;
    }
    if version < 9 {
        conn.execute_batch(&format!("BEGIN; {SCHEMA_V9} PRAGMA user_version = 9; COMMIT;"))?;
    }
    if version < 10 {
        conn.execute_batch(&format!("BEGIN; {SCHEMA_V10} PRAGMA user_version = 10; COMMIT;"))?;
    }
    if version < 11 {
        conn.execute_batch(&format!("BEGIN; {SCHEMA_V11} PRAGMA user_version = 11; COMMIT;"))?;
    }
    if version < 12 {
        conn.execute_batch(&format!("BEGIN; {SCHEMA_V12} PRAGMA user_version = 12; COMMIT;"))?;
    }
    if version < 13 {
        // Tag names are lowercase with `_` for spaces; names that become equal are joined.
        conn.execute_batch("BEGIN")?;
        let done = normalize_tag_names(conn).and_then(|()| Ok(conn.execute_batch("PRAGMA user_version = 13; COMMIT")?));
        if done.is_err() {
            let _ = conn.execute_batch("ROLLBACK");
        }
        done?;
    }
    if version < 14 {
        // When each tag was given, so a file lists them in the order they were added.
        conn.execute_batch("BEGIN; ALTER TABLE item_tags ADD COLUMN added INTEGER NOT NULL DEFAULT 0; PRAGMA user_version = 14; COMMIT;")?;
    }
    if version < 15 {
        // The file key of a protected zone's item, wrapped by the zone key. Always NULL in Public.
        conn.execute_batch("BEGIN; ALTER TABLE items ADD COLUMN wrapped_key BLOB; PRAGMA user_version = 15; COMMIT;")?;
    }
    if version < 16 {
        // What is needed to bring a deleted item or folder back.
        conn.execute_batch("BEGIN; ALTER TABLE trash ADD COLUMN payload TEXT; PRAGMA user_version = 16; COMMIT;")?;
    }
    if version < 17 {
        // The entry of the folder that took an item with it, so a folder shows as one line in the trash and
        // restores or purges everything it held. NULL for what was deleted on its own.
        conn.execute_batch("BEGIN; ALTER TABLE trash ADD COLUMN parent_entry TEXT; PRAGMA user_version = 17; COMMIT;")?;
    }
    if version < 18 {
        // A tag renamed while another zone was locked: kept inside the encrypted index of a zone that held the
        // tag, until the locked zone opens and can follow. `applied` lists the zones that already did. The
        // Public index never gets a row (its names are readable without a key).
        conn.execute_batch(
            "BEGIN;
             CREATE TABLE tag_renames (id TEXT PRIMARY KEY, old TEXT NOT NULL, new TEXT NOT NULL, at INTEGER NOT NULL, applied TEXT NOT NULL);
             PRAGMA user_version = 18; COMMIT;",
        )?;
    }
    if version < 19 {
        // Length of a video in milliseconds. NULL for images, and for a video until the app has played it once.
        conn.execute_batch("BEGIN; ALTER TABLE items ADD COLUMN duration INTEGER; PRAGMA user_version = 19; COMMIT;")?;
    }
    if version < 20 {
        // Moments the user marked in a video ("something happened here"), with a name they can change. They
        // live in the index of the zone that holds the video, so a protected zone's marks are encrypted with it.
        conn.execute_batch(
            "BEGIN;
             CREATE TABLE marks (
                 id      INTEGER PRIMARY KEY,
                 item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
                 at_ms   INTEGER NOT NULL,
                 name    TEXT NOT NULL
             );
             CREATE INDEX marks_by_item ON marks (item_id, at_ms);
             PRAGMA user_version = 20; COMMIT;",
        )?;
    }
    if version < 21 {
        // A video or song the user wants to pick up where it stopped: a row means "follow it", and `at_ms` is
        // where it was left. No row (the default) means it always starts at the beginning.
        conn.execute_batch(
            "BEGIN;
             CREATE TABLE resume (
                 item_id TEXT PRIMARY KEY REFERENCES items(id) ON DELETE CASCADE,
                 at_ms   INTEGER NOT NULL
             );
             PRAGMA user_version = 21; COMMIT;",
        )?;
    }
    if version < 22 {
        // The equalizer of a video or song, as the player's own JSON. No row (the default) plays it flat.
        conn.execute_batch(
            "BEGIN;
             CREATE TABLE eq (
                 item_id  TEXT PRIMARY KEY REFERENCES items(id) ON DELETE CASCADE,
                 settings TEXT NOT NULL
             );
             PRAGMA user_version = 22; COMMIT;",
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const KEY: [u8; 32] = [7; 32];

    fn bytes_of_all_files(dir: &Path) -> Vec<u8> {
        let mut all = Vec::new();
        for entry in fs::read_dir(dir).unwrap() {
            all.extend(fs::read(entry.unwrap().path()).unwrap());
        }
        all
    }

    #[test]
    fn an_encrypted_index_keeps_its_names_off_the_disk_and_opens_only_with_its_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("index.db");
        {
            let conn = open_zone(&path, &KEY, "zone-private").unwrap();
            conn.execute("INSERT INTO folders (id, parent_id, name) VALUES ('f1', 'zone-private', 'canary-folder-name')", []).unwrap();
            conn.execute("INSERT INTO tags (name) VALUES ('canary-tag-name')", []).unwrap();
        }
        // Not in the database, nor in its journal, nor anywhere else in the folder.
        let disk = bytes_of_all_files(dir.path());
        for canary in [&b"canary-folder-name"[..], b"canary-tag-name", b"SQLite format 3"] {
            assert!(!disk.windows(canary.len()).any(|w| w == canary));
        }
        let reopened = open_zone(&path, &KEY, "zone-private").unwrap();
        let name: String = reopened.query_row("SELECT name FROM folders WHERE id = 'f1'", [], |r| r.get(0)).unwrap();
        assert_eq!(name, "canary-folder-name");
    }

    #[test]
    fn a_wrong_key_a_plain_open_and_a_short_key_all_fail_without_saying_why() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("index.db");
        drop(open_zone(&path, &KEY, "zone-private").unwrap());
        assert!(matches!(open_zone(&path, &[8; 32], "zone-private"), Err(Error::Locked)));
        // Without a key the file is noise, and the plain open refuses it too.
        assert!(open(&path).is_err());
        assert!(matches!(open_zone(&path, &KEY[..16], "zone-private"), Err(Error::InvalidRequest)));
    }

    #[test]
    fn a_zone_index_has_its_own_root_and_the_same_schema_as_public() {
        let dir = tempfile::tempdir().unwrap();
        let conn = open_zone(&dir.path().join("index.db"), &KEY, "zone-hidden").unwrap();
        let roots: Vec<String> = conn
            .prepare("SELECT id FROM folders WHERE parent_id IS NULL")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap();
        assert_eq!(roots, ["zone-hidden"]);
        let version: i32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(version, SCHEMA_VERSION);
    }
}
