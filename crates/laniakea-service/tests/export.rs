//! Exporting a selection over HTTP, with the real key guardian.

use std::fs;
use std::time::Duration;

use serde_json::{Value, json};

mod common;
use common::{call, open};

#[test]
fn a_selection_is_copied_out_readable_and_a_locked_zone_gives_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let library = home.join("library");
    let (_runtime, addr, cookie) = open(home, &home.join("default"));
    let try_post = |path: &str, body: Value| call(addr, "POST", path, Some(&cookie), Some(&body));
    let post = |path: &str, body: Value| {
        let reply = try_post(path, body);
        assert_eq!(reply.status, 200, "{path}: {:?}", reply.body);
        reply.body
    };
    // Waits for every job and answers with the counts of the last one.
    let last_job = || {
        for _ in 0..500 {
            let jobs = call(addr, "GET", "/api/jobs", Some(&cookie), None).body;
            let jobs = jobs.as_array().unwrap();
            if jobs.iter().all(|job| job["finished"] == json!(true)) {
                return jobs.last().map(|job| (job["done"].as_u64().unwrap(), job["failed"].as_u64().unwrap()));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("the jobs did not finish");
    };
    let ids = |folder: &str| -> Vec<String> {
        let query = json!({ "folderId": folder, "text": "", "tags": [], "anyTags": [], "sort": "name", "deep": false });
        post("/api/items/ids", json!({ "query": query })).as_array().unwrap().iter().map(|id| id.as_str().unwrap().to_owned()).collect()
    };
    let read = |name: &str| fs::read_to_string(home.join("out").join(name)).ok();

    post("/api/setup", json!({ "path": library, "masterPassword": "throwaway", "hiddenPassword": "throwaway-hidden", "masterUnlocksSingle": true }));
    post("/api/unlock", json!({ "zone": "private", "password": "throwaway" }));
    for zone in ["public", "private"] {
        let path = home.join("note.txt");
        fs::write(&path, format!("from {zone}")).unwrap();
        post("/api/jobs/import", json!({ "folderId": format!("zone-{zone}"), "paths": [path], "mode": "move" }));
        last_job();
    }
    let picked = [ids("zone-public"), ids("zone-private")].concat();
    assert_eq!(picked.len(), 2);

    // Nowhere inside the library, nor to a folder that is not there.
    let refused = |path: std::path::PathBuf| try_post("/api/jobs/export", json!({ "itemIds": picked, "path": path }));
    for (path, code) in [(library.join("Public"), "export_inside_library"), (home.join("missing"), "invalid_path"), ("out".into(), "invalid_path")] {
        let reply = refused(path);
        assert_eq!((reply.status, reply.body["error"].as_str()), (400, Some(code)));
    }

    // Both have the same name: neither copy replaces the other, and the originals stay.
    fs::create_dir(home.join("out")).unwrap();
    post("/api/jobs/export", json!({ "itemIds": picked, "path": home.join("out") }));
    assert_eq!(last_job(), Some((2, 0)));
    assert_eq!((read("note.txt").as_deref(), read("note (2).txt").as_deref()), (Some("from public"), Some("from private")));
    assert_eq!([ids("zone-public"), ids("zone-private")].concat(), picked);

    // Once the zone is locked its files are out of reach, whatever ids the request names.
    post("/api/lock", json!({}));
    post("/api/jobs/export", json!({ "itemIds": picked, "path": home.join("out") }));
    assert_eq!(last_job(), Some((1, 1)));
    assert_eq!((read("note (3).txt").as_deref(), read("note (4).txt")), (Some("from public"), None));
}
