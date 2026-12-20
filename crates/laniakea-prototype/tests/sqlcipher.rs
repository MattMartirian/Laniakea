//! Q-06 / OD-05: SQLCipher with a raw 256-bit key, no readable canary in
//! the database, `-wal`, `-shm` or temp files, and FTS5 inside the
//! encrypted database.

use std::fs;
use std::path::Path;

use laniakea_crypto::keys::{SecretKey, SubkeyPurpose, new_id};
use rusqlite::{Connection, params};

const CANARY: &str = "CANARIO-7f3a9c-zona-privada-ñandú";

fn open(path: &Path, key: &SecretKey) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    // Must be the first statement on the connection.
    conn.execute_batch(&format!(
        "PRAGMA key = \"{}\";",
        key.sqlcipher_raw_key_literal().as_str()
    ))?;
    conn.execute_batch(
        "PRAGMA temp_store = MEMORY;
         PRAGMA journal_mode = WAL;
         PRAGMA secure_delete = ON;",
    )?;
    Ok(conn)
}

fn index_key() -> SecretKey {
    SecretKey::generate().derive(SubkeyPurpose::IndexDb, &new_id())
}

/// Look for the canary as UTF-8 and UTF-16 (both encodings SQLite may use)
/// in every file under `dir`. Returns the names of files that contain it.
fn files_with_canary(dir: &Path) -> Vec<String> {
    let utf8 = CANARY.as_bytes().to_vec();
    let utf16le: Vec<u8> = CANARY
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    let utf16be: Vec<u8> = CANARY
        .encode_utf16()
        .flat_map(|u| u.to_be_bytes())
        .collect();
    // A distinctive ASCII fragment too, in case of partial pages.
    let fragment = b"7f3a9c".to_vec();
    let mut hits = Vec::new();
    for entry in walk(dir) {
        let bytes = fs::read(&entry).unwrap_or_default();
        for needle in [&utf8, &utf16le, &utf16be, &fragment] {
            if bytes.windows(needle.len()).any(|w| w == needle.as_slice()) {
                hits.push(entry.file_name().unwrap().to_string_lossy().into_owned());
                break;
            }
        }
    }
    hits
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p))
        } else {
            out.push(p)
        }
    }
    out
}

fn fill(conn: &Connection) {
    conn.execute_batch(
        "CREATE TABLE items(id INTEGER PRIMARY KEY, name TEXT NOT NULL, tags TEXT NOT NULL);
         CREATE INDEX items_name ON items(name);
         CREATE VIRTUAL TABLE items_fts USING fts5(name, tags, content='items', content_rowid='id',
             tokenize = 'unicode61 remove_diacritics 2');
         CREATE VIRTUAL TABLE items_tri USING fts5(name, tokenize = 'trigram');",
    )
    .unwrap();
    let tx = conn.unchecked_transaction().unwrap();
    {
        let mut ins = tx
            .prepare("INSERT INTO items(id, name, tags) VALUES (?1, ?2, ?3)")
            .unwrap();
        let mut fts = tx
            .prepare("INSERT INTO items_fts(rowid, name, tags) VALUES (?1, ?2, ?3)")
            .unwrap();
        let mut tri = tx
            .prepare("INSERT INTO items_tri(rowid, name) VALUES (?1, ?2)")
            .unwrap();
        for i in 0..20_000i64 {
            let name = if i % 1000 == 7 {
                format!("{CANARY} {i}")
            } else {
                format!("Canción del verano {i}.mp3")
            };
            let tags = if i % 3 == 0 {
                "pelo_azul autor:ana_lopez"
            } else {
                "paisaje"
            };
            ins.execute(params![i, name, tags]).unwrap();
            fts.execute(params![i, name, tags]).unwrap();
            tri.execute(params![i, name]).unwrap();
        }
    }
    tx.commit().unwrap();
}

#[test]
fn sqlcipher_is_linked() {
    let conn = Connection::open_in_memory().unwrap();
    let v: String = conn
        .query_row("PRAGMA cipher_version", [], |r| r.get(0))
        .unwrap();
    assert!(v.starts_with('4'), "SQLCipher 4.x expected, got {v}");
}

/// Positive control: the same data in an unencrypted database must be found
/// by the scanner, otherwise the canary test proves nothing.
#[test]
fn canary_scanner_finds_plaintext() {
    let dir = tempfile::tempdir().unwrap();
    let conn = Connection::open(dir.path().join("plain.db")).unwrap();
    conn.execute_batch("PRAGMA journal_mode = WAL;").unwrap();
    fill(&conn);
    assert!(!files_with_canary(dir.path()).is_empty());
}

#[test]
fn raw_key_and_no_canary_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("index.db");
    let key = index_key();

    let conn = open(&db, &key).unwrap();
    let temp_store: i64 = conn
        .query_row("PRAGMA temp_store", [], |r| r.get(0))
        .unwrap();
    assert_eq!(temp_store, 2, "temp_store must be MEMORY");
    fill(&conn);

    // A large sort and a temporary index: with temp_store=MEMORY these must
    // not create files.
    let n: i64 = conn
        .query_row(
            "SELECT count(*) FROM (SELECT name FROM items ORDER BY tags || name DESC)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 20_000);

    // While the connection is open, the data lives in index.db-wal and
    // index.db-shm exists too. Check all three now.
    let names: Vec<String> = walk(dir.path())
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into())
        .collect();
    assert!(
        names.iter().any(|n| n.ends_with("-wal")),
        "expected a WAL file, got {names:?}"
    );
    assert!(
        names.iter().any(|n| n.ends_with("-shm")),
        "expected a SHM file, got {names:?}"
    );
    assert_eq!(
        files_with_canary(dir.path()),
        Vec::<String>::new(),
        "canary readable while open"
    );

    // The file does not even look like SQLite.
    let head = fs::read(&db).unwrap();
    assert!(!head.starts_with(b"SQLite format 3"));

    let check: Vec<String> = conn
        .prepare("PRAGMA cipher_integrity_check")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(check.is_empty(), "cipher_integrity_check: {check:?}");

    // Checkpoint and close, then check again.
    drop(conn);
    assert_eq!(
        files_with_canary(dir.path()),
        Vec::<String>::new(),
        "canary readable after close"
    );

    // Reopen with the right key: data is there.
    let conn = open(&db, &key).unwrap();
    let hits: i64 = conn
        .query_row(
            "SELECT count(*) FROM items WHERE name LIKE ?1",
            [format!("{CANARY}%")],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(hits, 20);
    drop(conn);

    // Wrong key: nothing opens, and the error says nothing about content.
    // SQLCipher logs failed HMAC checks to stderr by default; the service
    // must silence that (INV-S15), so this test does too.
    let conn = Connection::open(&db).unwrap();
    conn.execute_batch(&format!(
        "PRAGMA cipher_log_level = NONE; PRAGMA key = \"{}\";",
        index_key().sqlcipher_raw_key_literal().as_str()
    ))
    .unwrap();
    let err = conn
        .query_row("SELECT count(*) FROM items", [], |r| r.get::<_, i64>(0))
        .unwrap_err();
    assert!(
        err.to_string().contains("not a database"),
        "unexpected error: {err}"
    );

    // No key at all: same.
    let conn = Connection::open(&db).unwrap();
    assert!(
        conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r
            .get::<_, i64>(0))
            .is_err()
    );
}

#[test]
fn fts5_inside_encrypted_db() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("index.db");
    let key = index_key();
    let conn = open(&db, &key).unwrap();
    fill(&conn);
    drop(conn);

    let conn = open(&db, &key).unwrap();
    let count = |sql: &str, arg: &str| -> i64 { conn.query_row(sql, [arg], |r| r.get(0)).unwrap() };
    // Accent-insensitive match (remove_diacritics): "cancion" finds "Canción".
    assert_eq!(
        count(
            "SELECT count(*) FROM items_fts WHERE items_fts MATCH ?1",
            "cancion"
        ),
        19_980
    );
    // Prefix query.
    assert_eq!(
        count(
            "SELECT count(*) FROM items_fts WHERE items_fts MATCH ?1",
            "veran*"
        ),
        19_980
    );
    // Column filter on tags. unicode61 splits "pelo_azul" at the underscore,
    // so it is matched as the phrase "pelo azul" (the real tag index will
    // need its own tokenizer settings or a plain table, see report).
    assert_eq!(
        count(
            "SELECT count(*) FROM items_fts WHERE items_fts MATCH ?1",
            "tags:\"pelo_azul\""
        ),
        6_667
    );
    // Substring search with the trigram tokenizer.
    assert_eq!(
        count(
            "SELECT count(*) FROM items_tri WHERE items_tri MATCH ?1",
            "\"erano 1999\""
        ),
        11
    ); // 1999 and 19990..=19999
}
