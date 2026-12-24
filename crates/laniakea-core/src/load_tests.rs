//! Load tests: a library with 100,000 items must stay fast. They are slow to
//! set up, so they are ignored in a plain `cargo test`; CI runs them with
//! `cargo test -p laniakea-core --release -- --ignored`.
//!
//! The limits are generous on purpose (shared CI machines vary a lot): they
//! catch a query that turns from milliseconds into seconds, not small drifts.

use std::time::{Duration, Instant};

use rusqlite::params;

use crate::{ImportMode, ItemQuery, Library, PUBLIC_ROOT, SortKey, ids};

const N: usize = 100_000;
/// The most resident memory a load test may reach (Linux, in CI). They measured 11 to 40 MiB on Windows.
const MEMORY_LIMIT: u64 = 256 * 1024 * 1024;

/// Runs `work`, prints how long it took and fails when it took longer than `limit`.
fn within<T>(what: &str, limit: Duration, work: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = work();
    let took = start.elapsed();
    println!("{what}: {took:?} (limit {limit:?})");
    assert!(took <= limit, "{what} took {took:?}, over the limit of {limit:?}");
    out
}

fn query(folder: &str, sort: SortKey, text: &str, deep: bool) -> ItemQuery {
    ItemQuery { folder_id: folder.into(), text: text.into(), tags: vec![], any_tags: vec![], hidden_kinds: vec![], sort, deep }
}

/// Puts `n` invented items in `folder` straight into the index, in one transaction.
fn fill(library: &Library, folder: &str, n: usize) {
    let mut conn = library.db();
    let tx = conn.transaction().unwrap();
    {
        let mut insert = tx
            .prepare(
                "INSERT INTO items (id, folder_id, file_name, title, kind, size, modified, added, width, height, hash)
                 VALUES (?1, ?2, ?3, ?4, 'image', ?5, ?6, ?7, ?8, ?9, ?10)",
            )
            .unwrap();
        for i in 0..n as i64 {
            let name = format!("photo-{i:06}");
            insert
                .execute(params![
                    ids::new_id(),
                    folder,
                    format!("{name}.png"),
                    if i % 97 == 0 { format!("zebra {name}") } else { name },
                    1_000 + (i * 7919) % 5_000_000,
                    1_700_000_000 + (i * 104_729) % 90_000_000,
                    1_700_000_000 + i,
                    200 + (i % 7) * 100,
                    200 + (i % 5) * 150,
                    format!("{i:064x}"),
                ])
                .unwrap();
        }
    }
    tx.commit().unwrap();
}

#[test]
#[ignore = "load test: run with --ignored, in release mode"]
fn a_hundred_thousand_items_stay_fast() {
    let tmp = tempfile::tempdir().unwrap();
    let library = Library::open_with(&tmp.path().join("lib"), Box::new(crate::InProcessDecoder)).unwrap();
    let folder = library.create_folder(PUBLIC_ROOT, "Stress").unwrap();
    within("fill the index", Duration::from_secs(60), || fill(&library, &folder, N));

    let page = Duration::from_millis(400);
    for sort in [SortKey::Newest, SortKey::Oldest, SortKey::Name, SortKey::Size] {
        let first = within(&format!("first page, {sort:?}"), page, || library.list_items(&query(&folder, sort, "", false), 0, 100).unwrap());
        assert_eq!((first.total, first.items.len()), (N as u64, 100));
    }
    let last = within("last page by name", Duration::from_secs(2), || {
        library.list_items(&query(&folder, SortKey::Name, "", false), (N - 100) as u64, 100).unwrap()
    });
    assert_eq!(last.items.len(), 100);

    let ids = within("every id", Duration::from_secs(3), || library.list_item_ids(&query(&folder, SortKey::Name, "", false)).unwrap());
    assert_eq!(ids.len(), N);
    let shapes = within("every shape", Duration::from_secs(3), || library.list_shapes(&query(&folder, SortKey::Name, "", false)).unwrap());
    assert_eq!(shapes.len(), N);

    let found = within("text search", Duration::from_secs(3), || library.list_items(&query(&folder, SortKey::Name, "zebra", false), 0, 100).unwrap());
    assert_eq!(found.total, (N as u64).div_ceil(97));
    // Looking under the Public root lists everything below it.
    let deep = within("deep from the zone root", Duration::from_secs(3), || {
        library.list_items(&query(PUBLIC_ROOT, SortKey::Name, "", true), 0, 100).unwrap()
    });
    assert_eq!(deep.total, N as u64);

    // Manual order reads stored positions through an index. The first time a view is opened its
    // 100,000 entries get their positions (once; they are kept), so that first page is slow and the
    // rest are not.
    let manual = |offset: u64| library.list_items(&query(&folder, SortKey::Manual, "", false), offset, 100).unwrap();
    within("first page, Manual (positions handed out)", Duration::from_secs(20), || manual(0));
    within("first page, Manual", Duration::from_millis(400), || manual(0));
    within("last page, Manual", Duration::from_millis(1500), || manual(N as u64 - 100));
    let moving = vec![ids[10].clone(), ids[50_000].clone(), ids[99_990].clone()];
    within("reorder in a 100,000 view", Duration::from_millis(400), || library.reorder_items(&folder, &moving, Some(&ids[5])).unwrap());
    within("first page, Manual (after reorder)", Duration::from_millis(400), || manual(0));
    // The moved items now sit together, right before the one they were put in front of.
    let order = library.list_item_ids(&query(&folder, SortKey::Manual, "", false)).unwrap();
    assert_eq!(order.len(), N);
    let at = order.iter().position(|id| *id == ids[5]).unwrap();
    assert_eq!(order[at - 3..at], moving[..]);
    within("where subfolders sit", Duration::from_secs(3), || library.folder_slots(&folder, false).unwrap());

    // The whole run, with 100,000 items behind it, stays small (about 40 MiB measured on Windows).
    if let Some(peak) = peak_memory() {
        println!("peak memory: {} MiB (limit {} MiB)", peak >> 20, MEMORY_LIMIT >> 20);
        assert!(peak <= MEMORY_LIMIT, "reached {} MiB with {N} items", peak >> 20);
    }
}

/// The most resident memory this process has reached, where the operating system tells it (Linux, which is
/// where CI runs). Elsewhere the test still runs and only prints that it could not measure.
#[cfg(target_os = "linux")]
fn peak_memory() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let kib: u64 = status.lines().find(|l| l.starts_with("VmHWM:"))?.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib * 1024)
}

#[cfg(not(target_os = "linux"))]
fn peak_memory() -> Option<u64> {
    None
}

/// `count` video files of `each` bytes in `dir`: a real MP4 signature, then nothing. Where the file system
/// allows holes (ext4, as on CI) they take no disk; reading them gives zeros, so hashing still reads every byte.
fn empty_clips(dir: &std::path::Path, count: u64, each: u64) {
    use std::io::Write;
    std::fs::create_dir_all(dir).unwrap();
    for n in 0..count {
        let mut file = std::fs::File::create(dir.join(format!("clip-{n:03}.mp4"))).unwrap();
        file.write_all(&[0, 0, 0, 0x18, b'f', b't', b'y', b'p', b'i', b's', b'o', b'm', 0, 0, 2, 0]).unwrap();
        file.set_len(each).unwrap();
    }
}

/// A folder of 30 GB (GDD section 11, INV-R2): looking at it and importing it must not load it. `LANIAKEA_BIG_GIB`
/// sets another size, for a machine that cannot spare the disk (a file system without holes reserves it all).
#[test]
#[ignore = "load test: run with --ignored, in release mode"]
fn a_folder_of_thirty_gigabytes_is_scanned_and_imported_with_little_memory() {
    const FILES: u64 = 60;
    let gib: u64 = std::env::var("LANIAKEA_BIG_GIB").ok().and_then(|v| v.parse().ok()).unwrap_or(30);
    let each = gib * 1024 * 1024 * 1024 / FILES;
    let tmp = tempfile::tempdir().unwrap();
    let library = Library::open_with(&tmp.path().join("lib"), Box::new(crate::InProcessDecoder)).unwrap();

    // Files put in the library folder from outside, found by a scan: only their first bytes are read.
    empty_clips(&tmp.path().join("lib/Public/Seen"), FILES, each);
    let report = within("scan", Duration::from_secs(120), || library.scan().unwrap());
    assert_eq!((report.folders_added, report.items_added), (1, FILES));

    // Files brought in from another folder, moved in: each is hashed, one buffer at a time.
    let incoming = tmp.path().join("incoming");
    empty_clips(&incoming, FILES, each);
    let paths: Vec<_> = (0..FILES).map(|n| incoming.join(format!("clip-{n:03}.mp4"))).collect();
    let folder = library.create_folder(PUBLIC_ROOT, "Imported").unwrap();
    let report = within("import, moving", Duration::from_secs(900), || library.import(&folder, &paths, ImportMode::Move).unwrap());
    assert_eq!((report.imported, report.skipped, report.failed), (FILES, 0, 0));

    // The folders still list quickly with that much behind them.
    let page = within("first page of the imported folder", Duration::from_millis(400), || {
        library.list_items(&query(&folder, SortKey::Name, "", false), 0, 100).unwrap()
    });
    assert_eq!(page.total, FILES);

    match peak_memory() {
        Some(peak) => {
            println!("peak memory: {} MiB (limit {} MiB) for {gib} GiB", peak >> 20, MEMORY_LIMIT >> 20);
            assert!(peak <= MEMORY_LIMIT, "reached {} MiB handling {gib} GiB", peak >> 20);
        }
        None => println!("peak memory: not measured on this system"),
    }
}
