//! Moving folders between zones over HTTP, with the real key guardian.

use std::fs;
use std::time::Duration;

use serde_json::{Value, json};

mod common;
use common::{call, open};

#[test]
fn a_folder_goes_to_a_zone_as_a_job_and_comes_back_when_it_is_undone() {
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
    let last_job = || {
        for _ in 0..500 {
            let jobs = call(addr, "GET", "/api/jobs", Some(&cookie), None).body;
            let jobs = jobs.as_array().unwrap();
            if jobs.iter().all(|job| job["finished"] == json!(true)) {
                return jobs.last().unwrap().clone();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("the jobs did not finish");
    };

    post("/api/setup", json!({ "path": library, "masterPassword": "throwaway", "hiddenPassword": "throwaway-hidden", "masterUnlocksSingle": true }));
    post("/api/unlock", json!({ "zone": "private", "password": "throwaway" }));
    let trip = home.join("Trip");
    fs::create_dir_all(trip.join("day")).unwrap();
    fs::write(trip.join("a.txt"), "first").unwrap();
    fs::write(trip.join("day/b.txt"), "second").unwrap();
    post("/api/jobs/import", json!({ "folderId": "zone-public", "paths": [trip], "mode": "move" }));
    last_job();
    let public = library.join("Public/Trip");
    let children = |zone: &str| -> Vec<Value> {
        let tree = call(addr, "GET", "/api/tree", Some(&cookie), None).body;
        let root = tree.as_array().unwrap().iter().find(|root| root["id"] == json!(format!("zone-{zone}"))).unwrap().clone();
        root["children"].as_array().cloned().unwrap_or_default()
    };
    let id = children("public")[0]["id"].clone();
    let day = children("public")[0]["children"][0]["id"].clone();

    // Inside its zone it is done at once, and says so.
    let near = post("/api/jobs/move", json!({ "folderIds": [day], "folderId": "zone-public" }));
    assert_eq!((near["id"].clone(), near["result"]["folders"][0]["from"].clone()), (Value::Null, day.clone()));
    assert!(library.join("Public/day/b.txt").exists());
    post("/api/jobs/move", json!({ "folderIds": [day], "folderId": id }));
    assert!(public.join("day/b.txt").exists());
    assert_eq!(try_post("/api/jobs/move", json!({ "folderIds": [id], "folderId": day })).status, 400, "not into itself");

    // To another zone it is checked first and then runs as a job, which says what it did.
    let order = json!({ "folderIds": [id], "folderId": "zone-private" });
    let check = post("/api/jobs/move/check", order.clone());
    assert_eq!((check["needed"].clone(), check["missing"].clone(), check["blockedCount"].clone()), (json!(11), json!(0), json!(0)));
    let job = post("/api/jobs/move", order)["id"].clone();
    let ended = last_job();
    assert_eq!(
        (ended["id"].clone(), ended["kind"].clone(), ended["done"].clone(), ended["problem"].clone()),
        (job.clone(), json!("move"), json!(2), Value::Null)
    );
    assert!(!public.exists() && children("public").is_empty());
    assert_eq!(children("private")[0]["children"][0]["name"], json!("day"));
    let result = post("/api/jobs/move/result", json!({ "id": job }));
    let moved = result["folders"][0].clone();
    assert_eq!((moved["from"].clone(), moved["fromFolder"].clone(), moved["toZone"].clone()), (id, json!("zone-public"), json!("private")));

    // Undone, it is where it was and the zone has nothing of it.
    post("/api/jobs/move/undo", json!({ "folders": [{ "id": moved["to"], "folderId": moved["fromFolder"] }] }));
    assert_eq!(last_job()["done"], json!(2));
    assert_eq!(fs::read_to_string(public.join("day/b.txt")).unwrap(), "second");
    assert!(children("private").is_empty());

    // Once the zone is locked, neither what the move did nor the folder can be asked about.
    post("/api/lock", json!({}));
    assert_eq!(try_post("/api/jobs/move/result", json!({ "id": job })).status, 404);
    assert_eq!(try_post("/api/jobs/move", json!({ "folderId": "zone-private" })).status, 404);
}
