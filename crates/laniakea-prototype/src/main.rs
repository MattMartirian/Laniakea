//! Prototype benchmarks for the encryption core. Not part of the product.
//!
//! ```text
//! cargo run -p laniakea-prototype --release -- blocks          # Q-01 block size and AEAD
//! cargo run -p laniakea-prototype --release -- argon2 [threads] # Q-03 calibration
//! cargo run -p laniakea-prototype --release -- index [items]    # Q-41 1M-item SQLCipher index
//! ```
//!
//! Output is Markdown tables so it can be pasted into the report.

use std::fs::{self, File};
use std::hint::black_box;
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use laniakea_crypto::container::{Algorithm, DecryptReader, EncryptWriter, Params, StreamKind};
use laniakea_crypto::keys::{SecretKey, SubkeyPurpose, new_id};
use laniakea_crypto::password::{self, KdfParams};
use rusqlite::{Connection, params};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("blocks") => blocks(),
        Some("argon2") => argon2(args.get(1).and_then(|s| s.parse().ok())),
        Some("index") => index(
            args.get(1)
                .and_then(|s| s.parse().ok())
                .unwrap_or(1_000_000),
        ),
        _ => eprintln!("usage: laniakea-prototype <blocks | argon2 [threads] | index [items]>"),
    }
}

/// Small deterministic PRNG for test data and access patterns (not crypto).
struct XorShift(u64);
impl XorShift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn mib_s(bytes: usize, d: Duration) -> f64 {
    bytes as f64 / (1024.0 * 1024.0) / d.as_secs_f64()
}

fn scratch_dir() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/prototype-scratch");
    fs::create_dir_all(&dir).unwrap();
    dir
}

// ---------------------------------------------------------------- Q-01 ----

fn blocks() {
    const MEM_LEN: usize = 256 << 20; // 256 MiB in memory
    const DISK_LEN: u64 = 1 << 30; // 1 GiB on disk
    let mut rng = XorShift(0x9e3779b97f4a7c15);
    let mut plain = vec![0u8; MEM_LEN];
    for chunk in plain.chunks_mut(8) {
        chunk.copy_from_slice(&rng.next().to_le_bytes()[..chunk.len()]);
    }
    let key = SecretKey::generate();
    let id = new_id();

    println!(
        "## Block container, in memory ({} MiB, one thread)\n",
        MEM_LEN >> 20
    );
    println!(
        "| AEAD | block | encrypt MiB/s | decrypt MiB/s | overhead | random 4 KiB read (µs) |"
    );
    println!("|---|---|---|---|---|---|");
    for alg in [Algorithm::XChaCha20Poly1305, Algorithm::Aes256Gcm] {
        for log2 in 16..=20u8 {
            let params = Params {
                algorithm: alg,
                block_log2: log2,
            };
            let mut ct = Vec::with_capacity(MEM_LEN + MEM_LEN / 1000 + 4096);
            let t = Instant::now();
            let mut w = EncryptWriter::new(&mut ct, &key, id, StreamKind::Content, params).unwrap();
            w.write_all(&plain).unwrap();
            w.finish().unwrap();
            let enc = t.elapsed();

            let mut out = Vec::with_capacity(MEM_LEN);
            let t = Instant::now();
            let mut r =
                DecryptReader::new(std::io::Cursor::new(&ct), &key, &id, StreamKind::Content)
                    .unwrap();
            r.read_to_end(&mut out).unwrap();
            let dec = t.elapsed();
            assert_eq!(out.len(), MEM_LEN);
            assert!(out == plain);

            // Random 4 KiB reads: each one lands in a different block, so it
            // costs one full block decryption (cache miss), like a video seek.
            let n = 2000;
            let mut buf = [0u8; 4096];
            let t = Instant::now();
            for _ in 0..n {
                let pos = rng.below((MEM_LEN - 4096) as u64);
                r.seek(SeekFrom::Start(pos)).unwrap();
                r.read_exact(&mut buf).unwrap();
                black_box(&buf);
            }
            let seek = t.elapsed() / n;
            let overhead = (ct.len() - MEM_LEN) as f64 / MEM_LEN as f64 * 100.0;
            println!(
                "| {:?} | {} KiB | {:.0} | {:.0} | {:.3}% | {:.0} |",
                alg,
                1 << (log2 - 10),
                mib_s(MEM_LEN, enc),
                mib_s(MEM_LEN, dec),
                overhead,
                seek.as_secs_f64() * 1e6
            );
        }
    }
    drop(plain);

    println!(
        "\n## Block container, on disk ({} MiB file, XChaCha20-Poly1305, warm OS cache)\n",
        DISK_LEN >> 20
    );
    println!(
        "| block | write MiB/s | read MiB/s | open + first 1 MiB (ms) | random seek + 64 KiB read (µs) |"
    );
    println!("|---|---|---|---|---|");
    let path = scratch_dir().join("bench.lnk");
    let chunk = vec![0x5au8; 1 << 20];
    for log2 in 16..=20u8 {
        let params = Params {
            algorithm: Algorithm::XChaCha20Poly1305,
            block_log2: log2,
        };
        let t = Instant::now();
        let f = BufWriter::with_capacity(1 << 20, File::create(&path).unwrap());
        let mut w = EncryptWriter::new(f, &key, id, StreamKind::Content, params).unwrap();
        for _ in 0..(DISK_LEN >> 20) {
            w.write_all(&chunk).unwrap();
        }
        let f = w.finish().unwrap().into_inner().unwrap();
        f.sync_all().unwrap();
        let write = t.elapsed();

        let t = Instant::now();
        let mut r = DecryptReader::new(
            BufReader::new(File::open(&path).unwrap()),
            &key,
            &id,
            StreamKind::Content,
        )
        .unwrap();
        let mut first = vec![0u8; 1 << 20];
        r.read_exact(&mut first).unwrap();
        let first_mib = t.elapsed();

        let t = Instant::now();
        let mut sink = vec![0u8; 1 << 20];
        let mut total = 0;
        r.seek(SeekFrom::Start(0)).unwrap();
        loop {
            let n = r.read(&mut sink).unwrap();
            if n == 0 {
                break;
            }
            total += n;
        }
        let read = t.elapsed();
        assert_eq!(total as u64, DISK_LEN);

        let n = 500;
        let mut buf = vec![0u8; 64 << 10];
        let t = Instant::now();
        for _ in 0..n {
            r.seek(SeekFrom::Start(rng.below(DISK_LEN - (64 << 10))))
                .unwrap();
            r.read_exact(&mut buf).unwrap();
        }
        let seek = t.elapsed() / n;
        println!(
            "| {} KiB | {:.0} | {:.0} | {:.2} | {:.0} |",
            1 << (log2 - 10),
            mib_s(DISK_LEN as usize, write),
            mib_s(DISK_LEN as usize, read),
            first_mib.as_secs_f64() * 1e3,
            seek.as_secs_f64() * 1e6
        );
    }
    let _ = fs::remove_file(&path);
}

// ---------------------------------------------------------------- Q-03 ----

fn argon2(threads: Option<usize>) {
    if let Some(n) = threads {
        rayon::ThreadPoolBuilder::new()
            .num_threads(n)
            .build_global()
            .unwrap();
    }
    println!(
        "## Argon2id, {} rayon threads\n",
        threads.map_or_else(
            || format!("{} (all)", rayon::current_num_threads()),
            |n| n.to_string()
        )
    );
    println!("### Fixed parameters\n");
    println!("| m | t | p | time (ms) |");
    println!("|---|---|---|---|");
    let salt = [1u8; 16];
    for (m, t, p) in [
        (19, 2, 1),
        (64, 3, 1),
        (64, 3, 4),
        (256, 3, 4),
        (256, 4, 4),
        (512, 3, 4),
        (1024, 2, 4),
    ] {
        let params = KdfParams {
            m_kib: m * 1024,
            t,
            p,
        };
        password::derive_key(b"warm-up", &salt, &params).unwrap();
        let runs = 3;
        let start = Instant::now();
        for _ in 0..runs {
            black_box(password::derive_key(b"benchmark", &salt, &params).unwrap());
        }
        let d = start.elapsed() / runs;
        println!("| {m} MiB | {t} | {p} | {:.0} |", d.as_secs_f64() * 1e3);
    }
    println!("\n### Calibrated to 1 s\n");
    println!("| m | p | chosen t | measured (ms) |");
    println!("|---|---|---|---|");
    for (m, p) in [(64, 1), (64, 4), (128, 4), (256, 4), (512, 4)] {
        let c = password::calibrate(Duration::from_secs(1), m * 1024, p).unwrap();
        println!(
            "| {m} MiB | {p} | {} | {:.0} |",
            c.params.t,
            c.measured.as_secs_f64() * 1e3
        );
    }
}

// ---------------------------------------------------------------- Q-41 ----

fn rss_mib() -> f64 {
    memory_stats::memory_stats().map_or(0.0, |m| m.physical_mem as f64 / (1024.0 * 1024.0))
}

const WORDS: &[&str] = &[
    "vacaciones",
    "playa",
    "montaña",
    "gato",
    "perro",
    "receta",
    "factura",
    "captura",
    "fondo",
    "retrato",
    "paisaje",
    "concierto",
    "boceto",
    "mapa",
    "notas",
    "tutorial",
    "meme",
    "familia",
    "viaje",
    "proyecto",
    "pixel",
    "anime",
    "documental",
    "podcast",
    "música",
    "foto",
    "video",
    "dibujo",
    "plano",
    "manual",
    "libro",
    "clase",
];

fn index(items: usize) {
    let dir = scratch_dir().join("index-bench");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let db = dir.join("index.db");
    let key = SecretKey::generate().derive(SubkeyPurpose::IndexDb, &new_id());
    let folders = 10usize;
    let tags = 10_000usize;
    let tags_per_item = 4usize;
    println!(
        "## SQLCipher index: {items} items, {folders} folders, {tags} tags, {tags_per_item} tags per item\n"
    );

    let rss0 = rss_mib();
    let conn = Connection::open(&db).unwrap();
    conn.execute_batch(&format!(
        "PRAGMA key = \"{}\";",
        key.sqlcipher_raw_key_literal().as_str()
    ))
    .unwrap();
    conn.execute_batch(
        "PRAGMA temp_store = MEMORY;
         PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         CREATE TABLE items(
             id INTEGER PRIMARY KEY, uid BLOB NOT NULL, folder INTEGER NOT NULL, name TEXT NOT NULL,
             size INTEGER NOT NULL, created INTEGER NOT NULL, kind INTEGER NOT NULL);
         CREATE TABLE tags(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE);
         CREATE TABLE item_tags(item INTEGER NOT NULL, tag INTEGER NOT NULL, PRIMARY KEY(tag, item)) WITHOUT ROWID;
         CREATE VIRTUAL TABLE items_fts USING fts5(name, content='items', content_rowid='id',
             tokenize = 'unicode61 remove_diacritics 2');",
    )
    .unwrap();

    let mut rng = XorShift(42);
    let t = Instant::now();
    let tx = conn.unchecked_transaction().unwrap();
    {
        let mut ins_tag = tx
            .prepare("INSERT INTO tags(id, name) VALUES (?1, ?2)")
            .unwrap();
        for i in 0..tags {
            ins_tag
                .execute(params![
                    i as i64,
                    format!("{}_{}", WORDS[i % WORDS.len()], i)
                ])
                .unwrap();
        }
        let mut ins = tx
            .prepare("INSERT INTO items(id, uid, folder, name, size, created, kind) VALUES (?1,?2,?3,?4,?5,?6,?7)")
            .unwrap();
        let mut ins_fts = tx
            .prepare("INSERT INTO items_fts(rowid, name) VALUES (?1, ?2)")
            .unwrap();
        let mut ins_it = tx
            .prepare("INSERT OR IGNORE INTO item_tags(item, tag) VALUES (?1, ?2)")
            .unwrap();
        for i in 0..items as i64 {
            let name = format!(
                "{} {} {} {:06}.jpg",
                WORDS[rng.below(WORDS.len() as u64) as usize],
                WORDS[rng.below(WORDS.len() as u64) as usize],
                WORDS[rng.below(WORDS.len() as u64) as usize],
                rng.below(1_000_000)
            );
            let uid = rng.next().to_le_bytes().repeat(2);
            ins.execute(params![
                i,
                uid,
                (i as usize % folders) as i64,
                name,
                rng.below(50_000_000) as i64,
                1_700_000_000 + rng.below(100_000_000) as i64,
                rng.below(5) as i64
            ])
            .unwrap();
            ins_fts.execute(params![i, name]).unwrap();
            for _ in 0..tags_per_item {
                // Skewed tag popularity: low ids are far more common.
                let tag = (rng.below(tags as u64) * rng.below(tags as u64) / tags as u64) as i64;
                ins_it.execute(params![i, tag]).unwrap();
            }
        }
    }
    tx.commit().unwrap();
    let insert = t.elapsed();
    let t = Instant::now();
    conn.execute_batch(
        "CREATE INDEX items_folder_name ON items(folder, name COLLATE NOCASE, id);
         CREATE INDEX items_folder_created ON items(folder, created, id);
         CREATE INDEX item_tags_item ON item_tags(item);
         PRAGMA wal_checkpoint(TRUNCATE);",
    )
    .unwrap();
    let build_idx = t.elapsed();
    drop(conn);
    let size = fs::metadata(&db).unwrap().len() as f64 / (1024.0 * 1024.0);
    println!("| measure | value |");
    println!("|---|---|");
    println!(
        "| insert {items} items + FTS + tags (one transaction) | {:.1} s |",
        insert.as_secs_f64()
    );
    println!(
        "| build secondary indexes | {:.1} s |",
        build_idx.as_secs_f64()
    );
    println!("| database file size | {size:.0} MiB |");

    // Fresh connection: what "unlocking" the index costs.
    let rss_before_open = rss_mib();
    let t = Instant::now();
    let conn = Connection::open(&db).unwrap();
    conn.execute_batch(&format!(
        "PRAGMA key = \"{}\";",
        key.sqlcipher_raw_key_literal().as_str()
    ))
    .unwrap();
    conn.execute_batch("PRAGMA temp_store = MEMORY;").unwrap();
    let n: i64 = conn
        .query_row("SELECT count(*) FROM tags", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n as usize, tags);
    println!(
        "| open + key + first query | {:.1} ms |",
        t.elapsed().as_secs_f64() * 1e3
    );

    let per_folder = items / folders;
    let page = |conn: &Connection,
                after: Option<(String, i64)>|
     -> (Vec<(i64, String)>, Duration) {
        let t = Instant::now();
        let rows: Vec<(i64, String)> = match after {
            None => conn
                .prepare_cached(
                    "SELECT id, name FROM items WHERE folder = 3 ORDER BY name COLLATE NOCASE, id LIMIT 100",
                )
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap(),
            Some((name, id)) => conn
                .prepare_cached(
                    "SELECT id, name FROM items
                     WHERE folder = 3 AND name >= ?1 COLLATE NOCASE AND (name > ?1 COLLATE NOCASE OR id > ?2)
                     ORDER BY name COLLATE NOCASE, id LIMIT 100",
                )
                .unwrap()
                .query_map(params![name, id], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap(),
        };
        (rows, t.elapsed())
    };
    let (first, d) = page(&conn, None);
    println!(
        "| first page (100 of {per_folder} in a folder, sorted by name), cold | {:.2} ms |",
        d.as_secs_f64() * 1e3
    );
    let (_, d) = page(&conn, None);
    println!("| same page, warm | {:.2} ms |", d.as_secs_f64() * 1e3);
    let last = first.last().unwrap().clone();
    let (_, d) = page(&conn, Some((last.1, last.0)));
    println!(
        "| next page by cursor (keyset) | {:.2} ms |",
        d.as_secs_f64() * 1e3
    );
    let mid: (i64, String) = conn
        .query_row(
            "SELECT id, name FROM items WHERE folder = 3 ORDER BY name COLLATE NOCASE, id LIMIT 1 OFFSET ?1",
            [per_folder as i64 / 2],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    let (_, d) = page(&conn, Some((mid.1, mid.0)));
    println!(
        "| page by cursor in the middle of the folder | {:.2} ms |",
        d.as_secs_f64() * 1e3
    );
    let t = Instant::now();
    let _: i64 = conn
        .query_row(
            "SELECT id FROM items WHERE folder = 3 ORDER BY name COLLATE NOCASE, id LIMIT 1 OFFSET ?1",
            [per_folder as i64 / 2],
            |r| r.get(0),
        )
        .unwrap();
    println!(
        "| same middle page with OFFSET (what to avoid) | {:.2} ms |",
        t.elapsed().as_secs_f64() * 1e3
    );

    let timed_count = |sql: &str| -> (i64, Duration) {
        let t = Instant::now();
        let n: i64 = conn.query_row(sql, [], |r| r.get(0)).unwrap();
        (n, t.elapsed())
    };
    let (n, d) =
        timed_count("SELECT count(*) FROM items_fts WHERE items_fts MATCH 'montana AND gato'");
    println!(
        "| FTS5 search \"montana gato\" over all items ({n} hits) | {:.1} ms |",
        d.as_secs_f64() * 1e3
    );
    let (n, d) = timed_count(
        "SELECT count(*) FROM (SELECT rowid FROM items_fts WHERE items_fts MATCH 'vacac*' LIMIT 50)",
    );
    println!(
        "| FTS5 prefix search \"vacac*\", first 50 results ({n}) | {:.2} ms |",
        d.as_secs_f64() * 1e3
    );
    let (n, d) = timed_count(
        "SELECT count(*) FROM item_tags a JOIN item_tags b ON a.item = b.item JOIN items i ON i.id = a.item
         WHERE a.tag = 5 AND b.tag = 20 AND i.folder = 3",
    );
    println!(
        "| tags 5 AND 20 inside one folder ({n} hits) | {:.1} ms |",
        d.as_secs_f64() * 1e3
    );
    let (n, d) = timed_count(
        "SELECT count(*) FROM (SELECT i.id FROM item_tags a JOIN items i ON i.id = a.item
         WHERE a.tag = 5 AND i.folder = 3 ORDER BY i.created DESC LIMIT 100)",
    );
    println!(
        "| first 100 items with tag 5 in a folder, newest first ({n}) | {:.1} ms |",
        d.as_secs_f64() * 1e3
    );
    // Denormalized tag index: (tag, folder, created, item) answers "items with
    // this tag in this folder, newest first" from the index alone.
    let t = Instant::now();
    conn.execute_batch(
        "CREATE TABLE tag_index(tag INTEGER, folder INTEGER, created INTEGER, item INTEGER,
             PRIMARY KEY(tag, folder, created, item)) WITHOUT ROWID;
         INSERT INTO tag_index SELECT t.tag, i.folder, i.created, i.id FROM item_tags t JOIN items i ON i.id = t.item;",
    )
    .unwrap();
    println!(
        "| build denormalized tag index (tag, folder, created, item) | {:.1} s |",
        t.elapsed().as_secs_f64()
    );
    let (n, d) = timed_count(
        "SELECT count(*) FROM (SELECT item FROM tag_index WHERE tag = 5 AND folder = 3 ORDER BY created DESC LIMIT 100)",
    );
    println!(
        "| same query on the denormalized tag index ({n}) | {:.2} ms |",
        d.as_secs_f64() * 1e3
    );
    let (n, d) = timed_count(
        "SELECT count(*) FROM (SELECT a.item FROM tag_index a JOIN tag_index b
             ON b.tag = 20 AND b.folder = a.folder AND b.created = a.created AND b.item = a.item
         WHERE a.tag = 5 AND a.folder = 3 ORDER BY a.created DESC LIMIT 100)",
    );
    println!(
        "| tags 5 AND 20 in a folder, newest 100, denormalized ({n}) | {:.1} ms |",
        d.as_secs_f64() * 1e3
    );
    let tag_counts: (i64, i64) = conn
        .query_row(
            "SELECT (SELECT count(*) FROM item_tags WHERE tag = 5), (SELECT count(*) FROM item_tags WHERE tag = 20)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    println!(
        "| items with tag 5 / tag 20 (skewed popularity) | {} / {} |",
        tag_counts.0, tag_counts.1
    );
    let rss_query = rss_mib();
    println!(
        "| process memory after these queries (default page cache) | {:.0} MiB (+{:.0} MiB over before opening) |",
        rss_query,
        rss_query - rss_before_open
    );

    // The alternative Q-41 asks about: load the whole index into memory.
    struct Row {
        _id: i64,
        _uid: Vec<u8>,
        _folder: i64,
        _name: String,
        _size: i64,
        _created: i64,
        _kind: i64,
    }
    let rss_before = rss_mib();
    let t = Instant::now();
    let all: Vec<Row> = conn
        .prepare("SELECT id, uid, folder, name, size, created, kind FROM items")
        .unwrap()
        .query_map([], |r| {
            Ok(Row {
                _id: r.get(0)?,
                _uid: r.get(1)?,
                _folder: r.get(2)?,
                _name: r.get(3)?,
                _size: r.get(4)?,
                _created: r.get(5)?,
                _kind: r.get(6)?,
            })
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let load = t.elapsed();
    let rss_after = rss_mib();
    println!(
        "| load every item row into memory (alternative) | {:.1} s, +{:.0} MiB |",
        load.as_secs_f64(),
        rss_after - rss_before
    );
    drop(all);
    drop(conn);
    let _ = rss0;
    let _ = fs::remove_dir_all(&dir);
}
