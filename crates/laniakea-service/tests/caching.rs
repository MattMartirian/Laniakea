//! Nothing the API answers may be kept by the window: a file that is public today can move to a protected zone
//! tomorrow, and a cached thumbnail or name would outlive the move (INV-S5, INV-S11).

use std::fs;
use std::path::Path;

use laniakea_service::{Options, start};
use serde_json::json;

mod common;
use common::{call, fetch, open, png_noise};

#[test]
fn no_answer_of_the_api_may_be_cached() {
    if !std::env::var_os("LANIAKEA_WORKER").is_some_and(|p| Path::new(&p).is_file()) {
        assert!(std::env::var_os("CI").is_none(), "CI must build the worker and set LANIAKEA_WORKER");
        eprintln!("LANIAKEA_WORKER is not set: skipping the caching test");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let (runtime, addr, cookie) = open(&tmp.path().join("service"), &tmp.path().join("default"));
    for path in ["/api/status", "/api/tree", "/api/tags", "/api/items/00000000000000000000000000000000/thumb"] {
        let (_, headers, _) = fetch(addr, path, &cookie, "");
        assert!(headers.contains("cache-control: no-store"), "{path} may be cached:\n{headers}");
    }

    // A real public file, whole and in part.
    let library = tmp.path().join("files");
    let made = call(
        addr,
        "POST",
        "/api/setup",
        Some(&cookie),
        Some(
            &json!({ "path": library.to_string_lossy(), "masterPassword": "throwaway-master", "hiddenPassword": "throwaway-hidden", "masterUnlocksSingle": true }),
        ),
    );
    assert_eq!(made.status, 200, "{:?}", made.body);
    let source = tmp.path().join("picture.png");
    fs::write(&source, png_noise(40, 40, 1)).unwrap();
    let job = json!({ "folderId": "zone-public", "paths": [source.to_string_lossy()], "mode": "copy" });
    assert_eq!(call(addr, "POST", "/api/jobs/import", Some(&cookie), Some(&job)).status, 200);
    let query =
        json!({ "query": { "folderId": "zone-public", "text": "", "tags": [], "anyTags": [], "sort": "name", "deep": false }, "offset": 0, "limit": 20 });
    let id = (0..100)
        .find_map(|_| {
            let page = call(addr, "POST", "/api/items/list", Some(&cookie), Some(&query));
            let id = page.body["items"][0]["id"].as_str().map(str::to_owned);
            if id.is_none() {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            id
        })
        .expect("the import finished");
    for (range, status) in [("", 200), ("Range: bytes=0-3\r\n", 206)] {
        let (got, headers, _) = fetch(addr, &format!("/api/items/{id}/file"), &cookie, range);
        assert_eq!(got, status, "{headers}");
        assert!(headers.contains("cache-control: no-store"), "the file may be cached:\n{headers}");
    }
    drop(runtime);
}

#[test]
fn starting_the_app_clears_what_an_earlier_version_left_in_the_cache() {
    let tmp = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let running =
        runtime.block_on(start(Options { config_dir: tmp.path().join("service"), default_library: tmp.path().join("default"), portable: false })).unwrap();
    let token = running.launch_url.split("token=").nth(1).unwrap();
    let (_, headers, _) = fetch(running.addr, &format!("/launch?token={token}"), "", "");
    assert!(headers.contains("clear-site-data: \"cache\""), "{headers}");
}
