//! Pausing and cancelling long tasks over HTTP, with the real key guardian.

use std::fs::{self, File};
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

mod common;
use common::{call, files_under, open};

/// Big enough for the test to catch the task at work.
const BIG: u64 = 300 << 20;

struct App {
    _runtime: tokio::runtime::Runtime,
    addr: std::net::SocketAddr,
    cookie: String,
}

impl App {
    fn new(home: &Path) -> App {
        let (runtime, addr, cookie) = open(home, &home.join("default"));
        let app = App { _runtime: runtime, addr, cookie };
        app.post("/api/setup", json!({ "path": home.join("library"), "masterPassword": "throwaway", "masterUnlocksSingle": true }));
        app.unlock();
        app
    }

    fn unlock(&self) {
        assert_eq!(self.post("/api/unlock", json!({ "zone": "private", "password": "throwaway" })), json!({ "ok": true }));
    }

    fn post(&self, path: &str, body: Value) -> Value {
        let reply = call(self.addr, "POST", path, Some(&self.cookie), Some(&body));
        assert_eq!(reply.status, 200, "{path}: {:?}", reply.body);
        reply.body
    }

    fn order(&self, what: &str, job: &Value) -> bool {
        self.post(&format!("/api/jobs/{what}"), json!({ "id": job["id"] }))["ok"] == json!(true)
    }

    fn job(&self) -> Value {
        call(self.addr, "GET", "/api/jobs", Some(&self.cookie), None).body.as_array().unwrap().last().cloned().unwrap()
    }

    fn ended(&self) -> Value {
        for _ in 0..1500 {
            let job = self.job();
            if job["finished"] == json!(true) {
                return job;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("the job did not finish");
    }

    fn items(&self, folder: &str) -> Vec<Value> {
        let query = json!({ "folderId": folder, "text": "", "tags": [], "anyTags": [], "sort": "name", "deep": true });
        self.post("/api/items/ids", json!({ "query": query })).as_array().unwrap().clone()
    }

    /// Starts to move a file into a folder and pauses it there.
    fn pause_import(&self, file: &Path, folder: &str) -> Value {
        let job = self.post("/api/jobs/import", json!({ "folderId": folder, "paths": [file], "mode": "move", "leaveOut": false }));
        assert!(self.order("pause", &job), "it was in time");
        job
    }
}

/// A test that fails with a task paused must end all the same.
impl Drop for App {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.order("cancel", &self.job());
        }
    }
}

fn bytes_under(path: &Path) -> u64 {
    let mut files = Vec::new();
    files_under(path, &mut files);
    files.iter().filter_map(|f| fs::metadata(f).ok()).map(|m| m.len()).sum()
}

#[test]
fn a_task_can_be_paused_resumed_and_cancelled_in_the_middle_of_a_file() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let app = App::new(home);
    let big = home.join("big.bin");
    File::create(&big).unwrap().set_len(BIG).unwrap();
    let library = home.join("library");

    // Paused, it stays as it is; cancelled, nothing is left of it.
    let job = app.pause_import(&big, "zone-private");
    std::thread::sleep(Duration::from_millis(500));
    let copied = bytes_under(&library);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(bytes_under(&library), copied, "nothing is written while it is paused");
    let seen = app.job();
    assert_eq!((&seen["paused"], &seen["stoppable"], &seen["finished"]), (&json!(true), &json!(true), &json!(false)));
    // A backup would wait for it for ever.
    let backup = json!({ "path": home.join("copy.laniakea"), "password": "throwaway", "parts": all_parts(), "window": "" });
    let refused = call(app.addr, "POST", "/api/backup", Some(&app.cookie), Some(&backup));
    assert!(refused.status >= 400 && refused.body.to_string().contains("job_paused"), "{} {:?}", refused.status, refused.body);
    assert!(app.order("cancel", &job));
    let ended = app.ended();
    assert_eq!((&ended["problem"], &ended["done"], &ended["paused"]), (&json!("cancelled"), &json!(0), &json!(false)));
    assert!(app.items("zone-private").is_empty() && fs::metadata(&big).unwrap().len() == BIG);
    assert!(bytes_under(&library) < BIG / 10);
    assert!(!app.order("cancel", &job) && !app.order("pause", &job), "it is over");

    // Locking its zone ends a paused one: it does not keep the keys.
    app.pause_import(&big, "zone-private");
    app.post("/api/lock", json!({ "zone": "private" }));
    for _ in 0..500 {
        if bytes_under(&library) < BIG / 10 {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(bytes_under(&library) < BIG / 10 && big.exists());
    app.unlock();
    assert!(app.items("zone-private").is_empty());

    // Resumed, it ends as if nothing had happened.
    let job = app.pause_import(&big, "zone-private");
    assert!(app.order("resume", &job));
    let ended = app.ended();
    assert_eq!((&ended["problem"], &ended["done"]), (&json!(null), &json!(1)));
    let ids = app.items("zone-private");
    assert!(ids.len() == 1 && !big.exists());

    // Half of a readable copy is not left behind.
    let out = home.join("out");
    fs::create_dir(&out).unwrap();
    let job = app.post("/api/jobs/export", json!({ "itemIds": ids, "path": out }));
    assert!(app.order("cancel", &job));
    assert_eq!(app.ended()["problem"], json!("cancelled"));
    assert_eq!((fs::read_dir(&out).unwrap().count(), app.items("zone-private").len()), (0, 1));
}

fn all_parts() -> Value {
    let zone = json!({ "structure": true, "files": true });
    json!({ "settings": true, "public": zone, "private": zone, "hidden": zone })
}
