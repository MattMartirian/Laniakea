//! Deleting a selection over HTTP, with the real key guardian: files of several zones in one request, each one going
//! where its own zone says.

use std::fs;
use std::time::Duration;

use serde_json::{Value, json};

mod common;
use common::{call, files_under, open};

#[test]
fn a_selection_is_deleted_as_each_zone_says_and_a_locked_zone_is_left_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let library = home.join("library");
    let (_runtime, addr, cookie) = open(home, &home.join("default"));
    let post = |path: &str, body: Value| {
        let reply = call(addr, "POST", path, Some(&cookie), Some(&body));
        assert_eq!(reply.status, 200, "{path}: {:?}", reply.body);
        reply.body
    };
    let get = |path: &str| call(addr, "GET", path, Some(&cookie), None).body;
    let jobs_done = || {
        for _ in 0..500 {
            if get("/api/jobs").as_array().unwrap().iter().all(|job| job["finished"] == json!(true)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("the jobs did not finish: {}", get("/api/jobs"));
    };
    let names = |folder: &str| -> Vec<(String, String)> {
        let query = json!({ "folderId": folder, "text": "", "tags": [], "anyTags": [], "sort": "name", "deep": false });
        let page = post("/api/items/list", json!({ "query": query, "offset": 0, "limit": 20 }));
        let text = |item: &Value, key: &str| item[key].as_str().unwrap().to_owned();
        page["items"].as_array().unwrap().iter().map(|item| (text(item, "name"), text(item, "id"))).collect()
    };
    let trashed = |zone: &str| get(&format!("/api/trash?zone={zone}")).as_array().map_or(0, Vec::len);
    let unlock = |zone: &str, password: &str| assert_eq!(post("/api/unlock", json!({ "zone": zone, "password": password }))["ok"], json!(true));

    post("/api/setup", json!({ "path": library, "masterPassword": "throwaway", "hiddenPassword": "throwaway-hidden", "masterUnlocksSingle": true }));
    unlock("private", "throwaway");
    unlock("hidden", "throwaway-hidden");
    let zones = ["public", "private", "hidden"];
    for zone in zones {
        let paths: Vec<_> = (1..=3).map(|n| home.join(format!("{zone}-{n}.txt"))).collect();
        paths.iter().for_each(|path| fs::write(path, path.to_string_lossy().as_bytes()).unwrap());
        post("/api/jobs/import", json!({ "folderId": format!("zone-{zone}"), "paths": paths, "mode": "move" }));
    }
    jobs_done();
    // Two of the three files of each zone.
    let picked: Vec<String> = zones.iter().flat_map(|zone| names(&format!("zone-{zone}")).into_iter().take(2).map(|(_, id)| id)).collect();
    assert_eq!(picked.len(), 6);

    // Private deletes for good, Public uses its trash, and Hidden is closed by the time the request arrives.
    post("/api/delete-policy", json!({ "zone": "private", "on": true }));
    post("/api/lock", json!({}));
    unlock("private", "throwaway");
    post("/api/jobs/delete", json!({ "itemIds": picked }));
    jobs_done();

    let left = |zone: &str| names(&format!("zone-{zone}")).into_iter().map(|(name, _)| name).collect::<Vec<_>>();
    assert_eq!((left("public"), trashed("public")), (vec!["public-3.txt".to_owned()], 2));
    assert_eq!((left("private"), trashed("private")), (vec!["private-3.txt".to_owned()], 0));
    unlock("hidden", "throwaway-hidden");
    assert_eq!((left("hidden").len(), trashed("hidden")), (3, 0));
    let mut on_disk = Vec::new();
    files_under(&library.join("Public"), &mut on_disk);
    assert_eq!(on_disk.iter().filter(|path| path.extension().is_some_and(|ext| ext == "txt")).count(), 1);
}
