//! Load tests: a library with 100,000 items must stay fast. They are slow to
//! set up, so they are ignored in a plain `cargo test`; CI runs them with
//! `cargo test -p laniakea-core --release -- --ignored`.
//!
//! The limits are generous on purpose (shared CI machines vary a lot): they
//! catch a query that turns from milliseconds into seconds, not small drifts.

use std::time::{Duration, Instant};

use rusqlite::params;

use crate::{ItemQuery, Library, PUBLIC_ROOT, SortKey, ids};

const N: usize = 100_000;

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
}
