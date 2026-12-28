//! Importing over HTTP, with the real key guardian: all of it or nothing.

use std::fs;
use std::time::Duration;

use serde_json::{Value, json};

mod common;
use common::{call, open};

#[test]
fn an_import_is_checked_first_and_one_that_cannot_be_whole_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let (_runtime, addr, cookie) = open(home, &home.join("default"));
    let post = |path: &str, body: Value| {
        let reply = call(addr, "POST", path, Some(&cookie), Some(&body));
        assert_eq!(reply.status, 200, "{path}: {:?}", reply.body);
        reply.body
    };
    let last_job = || {
        for _ in 0..500 {
            let jobs = call(addr, "GET", "/api/jobs", Some(&cookie), None).body;
            let last = jobs.as_array().unwrap().last().cloned().unwrap();
            if last["finished"] == json!(true) {
                return last;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("the job did not finish");
    };
    let count = |folder: &str| {
        let query = json!({ "folderId": folder, "text": "", "tags": [], "anyTags": [], "sort": "name", "deep": true });
        post("/api/items/ids", json!({ "query": query })).as_array().unwrap().len()
    };

    let library = home.join("library");
    post("/api/setup", json!({ "path": library, "masterPassword": "throwaway", "hiddenPassword": "throwaway-hidden", "masterUnlocksSingle": true }));
    post("/api/unlock", json!({ "zone": "private", "password": "throwaway" }));

    let trip = home.join("Trip");
    fs::create_dir(&trip).unwrap();
    fs::write(trip.join("note.txt"), "hello").unwrap();
    fs::write(trip.join("clip.mp4"), b"\0\0\0\x18ftypisom\0\0\x02\0").unwrap();

    // One that cannot be read is told about before anything starts, and by name.
    let order = |leave_out: bool| json!({ "folderId": "zone-private", "paths": [trip, home.join("gone.txt")], "mode": "move", "leaveOut": leave_out });
    let checked = post("/api/jobs/import/check", order(false));
    assert_eq!((&checked["blocked"], &checked["blockedCount"], &checked["missing"]), (&json!(["gone.txt"]), &json!(1), &json!(0)));
    assert_eq!(checked["needed"], json!(21), "both files: the originals stay until the end");

    // Started all the same, it is called off and nothing has moved.
    post("/api/jobs/import", order(false));
    let job = last_job();
    assert_eq!((&job["problem"], &job["blocked"], &job["done"]), (&json!("unsupported"), &json!("gone.txt"), &json!(0)));
    assert_eq!((count("zone-private"), trip.join("note.txt").exists()), (0, true));

    // Without it the rest arrives.
    post("/api/jobs/import", order(true));
    let job = last_job();
    assert_eq!((&job["problem"], &job["done"], &job["failed"], &job["kept"]), (&Value::Null, &json!(2), &json!(1), &json!(0)));
    assert_eq!((count("zone-private"), trip.join("note.txt").exists(), trip.join("clip.mp4").exists()), (2, false, false));

    // Nothing was cut, so there is nothing to tell.
    assert_eq!(post("/api/jobs/cut", json!({})), json!([]));
}
