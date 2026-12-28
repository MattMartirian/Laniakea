//! Folders and files with a password of their own over HTTP, with the real key guardian.

use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

mod common;
use common::{Reply, call, open};

struct App {
    addr: SocketAddr,
    cookie: String,
    library: PathBuf,
    _runtime: tokio::runtime::Runtime,
}

impl App {
    /// A service with a library, its zones made and locked.
    fn new(home: &Path, master: &str) -> App {
        let (runtime, addr, cookie) = open(home, &home.join("default"));
        let app = App { addr, cookie, library: home.join("library"), _runtime: runtime };
        app.post("/api/setup", json!({ "path": app.library, "masterPassword": master, "hiddenPassword": "throwaway-hidden", "masterUnlocksSingle": true }));
        app
    }

    fn ask(&self, path: &str, body: Value) -> Reply {
        call(self.addr, "POST", path, Some(&self.cookie), Some(&body))
    }

    fn post(&self, path: &str, body: Value) -> Value {
        let reply = self.ask(path, body);
        assert_eq!(reply.status, 200, "{path}: {:?}", reply.body);
        reply.body
    }

    fn get(&self, path: &str) -> Value {
        call(self.addr, "GET", path, Some(&self.cookie), None).body
    }

    fn unlocks(&self, zone: &str, password: &str) -> bool {
        self.post("/api/unlock", json!({ "zone": zone, "password": password }))["ok"] == json!(true)
    }

    fn last_job(&self) -> Value {
        for _ in 0..500 {
            let jobs = self.get("/api/jobs");
            let jobs = jobs.as_array().unwrap();
            if jobs.iter().all(|job| job["finished"] == json!(true)) {
                return jobs.last().unwrap().clone();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("the jobs did not finish");
    }

    /// Puts a folder `Trip` with two files in a zone, and answers with its id.
    fn trip(&self, zone: &str) -> String {
        let trip = self.library.with_file_name("Trip");
        fs::create_dir_all(trip.join("day")).unwrap();
        fs::write(trip.join("a.txt"), "first").unwrap();
        fs::write(trip.join("day/b.txt"), "second").unwrap();
        self.post("/api/jobs/import", json!({ "folderId": format!("zone-{zone}"), "paths": [trip], "mode": "move" }));
        assert_eq!(self.last_job()["problem"], Value::Null);
        self.root(zone)["children"][0]["id"].as_str().unwrap().to_owned()
    }

    fn root(&self, zone: &str) -> Value {
        self.get("/api/tree").as_array().unwrap().iter().find(|root| root["zone"] == json!(zone)).cloned().unwrap_or_default()
    }

    /// Gives a folder a password, and answers with the id it has from then on.
    fn protect(&self, folder: &str, password: &str, master: &str, hide_name: bool) -> String {
        let order = json!({ "id": folder, "password": password, "master": master, "hideName": hide_name });
        assert_eq!(self.post("/api/vaults/protect", order)["ok"], json!(true));
        let job = self.last_job();
        assert_eq!((&job["kind"], &job["problem"], &job["done"]), (&json!("protect"), &Value::Null, &json!(2)));
        job["folderId"].as_str().unwrap().to_owned()
    }

    /// The files at a folder and under it.
    fn items(&self, folder: &str) -> Vec<Value> {
        let query = json!({ "folderId": folder, "text": "", "tags": [], "anyTags": [], "sort": "name", "deep": true });
        let page = self.ask("/api/items/list", json!({ "query": query, "offset": 0, "limit": 20 }));
        page.body["items"].as_array().cloned().unwrap_or_default()
    }

    /// Their names.
    fn files(&self, folder: &str) -> Vec<String> {
        self.items(folder).iter().map(|item| item["name"].as_str().unwrap().to_owned()).collect()
    }
}

#[test]
fn a_folder_gets_a_password_opens_with_it_or_the_master_one_and_loses_it() {
    for zone in ["public", "private"] {
        let tmp = tempfile::tempdir().unwrap();
        let app = App::new(tmp.path(), "throwaway");
        assert!(app.unlocks("private", "throwaway"));
        let folder = app.trip(zone);

        let check = app.post("/api/vaults/check", json!({ "id": folder }));
        assert_eq!((&check["needed"], &check["blockedCount"]), (&json!(if zone == "public" { 11 } else { 0 }), &json!(0)));
        let order = json!({ "id": folder, "password": "own", "master": "not it" });
        assert_eq!(app.post("/api/vaults/protect", order), json!({ "ok": false }));
        assert_eq!(app.ask("/api/vaults/protect", json!({ "id": folder, "password": "", "master": "throwaway" })).status, 400);
        assert_eq!(app.root(zone)["children"][0]["vault"], json!(false));

        // It stays open for whoever did it.
        let id = app.protect(&folder, "own", "throwaway", false);
        let lock = format!("vault:{id}");
        let node = app.root(zone)["children"][0].clone();
        assert_eq!((&node["id"], &node["name"], &node["vault"], &node["locked"]), (&json!(id), &json!("Trip"), &json!(true), &json!(false)));
        assert_eq!(app.files(&id), ["a.txt", "b.txt"]);
        assert_eq!(app.files("root"), ["a.txt", "b.txt"]);
        assert!(!app.library.join("Public/Trip").exists());
        // There is nothing of it to show in the Explorer, open or not.
        let inside = app.items(&id)[0]["id"].clone();
        for body in [json!({ "id": id, "folder": true }), json!({ "id": inside, "folder": false })] {
            assert_eq!(app.ask("/api/reveal", body).status, 404);
        }

        app.post("/api/lock", json!({ "zone": lock }));
        let node = app.root(zone)["children"][0].clone();
        assert_eq!((&node["name"], &node["locked"], &node["count"], &node["children"]), (&json!("Trip"), &json!(true), &Value::Null, &json!([])));
        assert!(app.files("root").is_empty());
        let list = json!({ "query": { "folderId": id, "text": "", "sort": "name" }, "offset": 0, "limit": 20 });
        assert_eq!(app.ask("/api/items/list", list).status, 404);
        for (path, body) in [
            ("/api/vaults/unprotect", json!({ "id": id })),
            ("/api/vaults/hide", json!({ "id": id, "name": true })),
            ("/api/protected/zone-password", json!({ "zone": lock, "current": "own", "new": "x" })),
            ("/api/folders", json!({ "parentId": id, "name": "x" })),
        ] {
            assert_eq!(app.ask(path, body).status, 404, "{path}");
        }

        assert!(!app.unlocks(&lock, "not it") && app.unlocks(&lock, "own"));
        app.post("/api/lock", json!({ "zone": lock }));
        assert!(app.unlocks(&lock, "throwaway"), "the master password opens everything");
        assert_eq!(app.post("/api/protected/zone-password", json!({ "zone": lock, "current": "own", "new": null }))["ok"], json!(false));
        assert_eq!(app.post("/api/protected/zone-password", json!({ "zone": lock, "current": "own", "new": "other" }))["ok"], json!(true));
        app.post("/api/lock", json!({}));
        app.post("/api/protected/settings", json!({ "masterUnlocksSingle": false }));
        if zone == "private" {
            assert!(!app.unlocks(&lock, "other"), "a folder of a locked zone does not exist");
            app.post("/api/unlock-all", json!({ "password": "throwaway" }));
            app.post("/api/lock", json!({ "zone": lock }));
        }
        assert!(!app.unlocks(&lock, "throwaway") && !app.unlocks(&lock, "own") && app.unlocks(&lock, "other"));

        app.post("/api/lock", json!({}));
        assert_eq!(app.post("/api/unlock-all", json!({ "password": "throwaway" }))["ok"], json!(true));
        assert_eq!(app.files(&id), ["a.txt", "b.txt"]);

        app.post("/api/vaults/unprotect", json!({ "id": id }));
        let job = app.last_job();
        assert_eq!((&job["kind"], &job["problem"]), (&json!("unprotect"), &Value::Null));
        let node = app.root(zone)["children"][0].clone();
        assert_eq!((&node["id"], &node["name"], &node["vault"]), (&job["folderId"], &json!("Trip"), &json!(false)));
        assert_eq!(app.files("root"), ["a.txt", "b.txt"]);
        assert_eq!(app.library.join("Public/Trip/day/b.txt").exists(), zone == "public");
        assert!(!app.unlocks(&lock, "other"), "there is no such folder any more");
    }
}

#[test]
fn a_hidden_name_is_not_told_and_locking_a_zone_locks_what_is_in_it() {
    let tmp = tempfile::tempdir().unwrap();
    let app = App::new(tmp.path(), "throwaway");
    assert!(app.unlocks("private", "throwaway"));
    let folder = app.trip("private");
    let day = app.root("private")["children"][0]["children"][0]["id"].as_str().unwrap().to_owned();
    let inner = app.post("/api/vaults/protect", json!({ "id": day, "password": "inner", "master": "throwaway" }));
    assert_eq!(inner["ok"], json!(true));
    let inner = app.last_job()["folderId"].as_str().unwrap().to_owned();
    assert_eq!(app.post("/api/vaults/protect", json!({ "id": folder, "password": "outer", "master": "throwaway", "hideName": true }))["ok"], json!(true));
    let outer = app.last_job()["folderId"].as_str().unwrap().to_owned();
    assert_eq!(app.root("private")["children"][0]["name"], json!("Trip"));

    app.post("/api/lock", json!({ "zone": "private" }));
    assert!(app.files("root").is_empty());
    assert!(!app.unlocks(&format!("vault:{outer}"), "outer") && app.unlocks("private", "throwaway"));
    let node = app.root("private")["children"][0].clone();
    assert_eq!((&node["name"], &node["nameHidden"], &node["locked"]), (&json!(""), &json!(true), &json!(true)));
    assert!(!app.get("/api/tree").to_string().contains("Trip"));
    assert_eq!(app.ask(&format!("/api/folders/{outer}/rename"), json!({ "name": "x" })).status, 404);
    assert!(!app.unlocks(&format!("vault:{inner}"), "inner"), "nobody can see it yet");
    assert!(app.unlocks(&format!("vault:{outer}"), "outer"));
    assert_eq!(app.files(&outer), ["a.txt"]);
    assert!(app.unlocks(&format!("vault:{inner}"), "inner"));
    assert_eq!(app.files(&outer), ["a.txt", "b.txt"]);

    // Deleted, it is locked at once, and nothing opens it until it is back.
    app.post("/api/jobs/delete", json!({ "folderIds": [outer] }));
    assert_eq!(app.last_job()["done"], json!(1));
    assert!(!app.unlocks(&format!("vault:{outer}"), "outer"));
    let trash = app.get("/api/trash?zone=private");
    assert_eq!((&trash[0]["vault"], &trash[0]["name"]), (&json!(true), &json!("")));
    app.post("/api/trash/restore", json!({ "zone": "private", "id": trash[0]["id"] }));
    assert_eq!(app.root("private")["children"][0]["locked"], json!(true));
    assert_eq!(app.post("/api/unlock-all", json!({ "password": "throwaway" }))["ok"], json!(true));
    assert_eq!(app.files(&outer), ["a.txt", "b.txt"]);
}

#[test]
fn a_backup_brings_it_to_a_library_with_another_master_password_and_it_keeps_its_own() {
    let tmp = tempfile::tempdir().unwrap();
    let old = App::new(&tmp.path().join("old"), "throwaway-old");
    let trip = old.trip("public");
    let alone = old.library.with_file_name("c.txt");
    fs::write(&alone, "third").unwrap();
    old.post("/api/jobs/import", json!({ "folderId": "zone-public", "paths": [alone], "mode": "move" }));
    old.last_job();
    let alone = old.items("root").pop().unwrap()["id"].clone();
    old.post("/api/vaults/protect", json!({ "id": alone, "password": "of the file", "master": "throwaway-old" }));
    let alone = old.last_job()["folderId"].as_str().unwrap().to_owned();
    let id = old.protect(&trip, "own", "throwaway-old", false);
    let file = tmp.path().join("copy.lkbackup");
    let zone = json!({ "structure": true, "files": true });
    let parts = json!({ "settings": false, "public": zone, "private": zone, "hidden": zone });
    let wait = |app: &App| {
        for _ in 0..3000 {
            let now = app.get("/api/backup");
            if now["finished"] == json!(true) {
                assert_eq!(now["error"], Value::Null);
                return now;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("the backup did not finish");
    };
    old.post("/api/backup", json!({ "path": file, "password": "throwaway-old", "parts": parts, "window": "" }));
    wait(&old);

    let new = App::new(&tmp.path().join("new"), "throwaway-new");
    new.post("/api/backup/restore", json!({ "path": file, "password": "throwaway-old", "into": "merge", "currentPassword": "throwaway-new" }));
    assert_eq!(wait(&new)["merged"]["added"], json!(3));
    let lock = format!("vault:{id}");
    assert_eq!(new.root("public")["children"][0]["locked"], json!(true));
    assert!(!new.unlocks(&lock, "throwaway-old") && new.unlocks(&lock, "own"));
    assert_eq!(new.files(&id), ["a.txt", "b.txt"]);
    new.post("/api/lock", json!({}));
    assert!(new.unlocks(&lock, "throwaway-new"));
    let file_lock = format!("vault:{alone}");
    let item = new.items("zone-public").into_iter().find(|item| item["id"] == json!(alone)).unwrap();
    assert_eq!((&item["name"], &item["locked"]), (&json!("c.txt"), &json!(true)));
    assert!(new.unlocks(&file_lock, "of the file") && new.unlocks(&file_lock, "throwaway-new"));

    // Again, there is nothing to add.
    new.post("/api/backup/dismiss", json!({}));
    new.post("/api/backup/restore", json!({ "path": file, "password": "throwaway-old", "into": "merge", "currentPassword": "throwaway-new" }));
    let again = wait(&new)["merged"].clone();
    assert_eq!((&again["added"], &again["same"]), (&json!(0), &json!(3)));
}

#[test]
fn a_file_gets_a_password_opens_with_it_or_the_master_one_and_loses_it() {
    for zone in ["public", "private"] {
        let tmp = tempfile::tempdir().unwrap();
        let app = App::new(tmp.path(), "throwaway");
        assert!(app.unlocks("private", "throwaway"));
        let folder = app.trip(zone);
        let file = app.items(&folder)[0]["id"].clone();
        app.post("/api/tags/assign", json!({ "ids": [file], "tags": ["sea"] }));

        let check = app.post("/api/vaults/check", json!({ "id": file }));
        assert_eq!((&check["needed"], &check["blockedCount"]), (&json!(if zone == "public" { 5 } else { 0 }), &json!(0)));
        assert_eq!(app.post("/api/vaults/protect", json!({ "id": file, "password": "own", "master": "not it" })), json!({ "ok": false }));
        assert_eq!(app.post("/api/vaults/protect", json!({ "id": file, "password": "own", "master": "throwaway", "hideTags": true }))["ok"], json!(true));
        let job = app.last_job();
        assert_eq!((&job["kind"], &job["problem"], &job["done"]), (&json!("protect"), &Value::Null, &json!(1)));
        let id = job["folderId"].as_str().unwrap().to_owned();
        let lock = format!("vault:{id}");
        let item = app.items(&folder)[0].clone();
        assert_eq!((&item["id"], &item["vault"], &item["locked"], &item["tags"]), (&json!(id), &json!(true), &Value::Null, &json!(["sea"])));
        let read = |id: &str| call(app.addr, "GET", &format!("/api/items/{id}/file"), Some(&app.cookie), None).status;
        let export = tmp.path().join("out");
        fs::create_dir_all(&export).unwrap();
        app.post("/api/jobs/export", json!({ "itemIds": [id], "path": export }));
        assert_eq!((&app.last_job()["done"], fs::read(export.join("a.txt")).unwrap().as_slice()), (&json!(1), &b"first"[..]));

        app.post("/api/lock", json!({ "zone": lock }));
        let item = app.items(&folder)[0].clone();
        assert_eq!((&item["name"], &item["locked"], &item["tagsHidden"], &item["tags"]), (&json!("a.txt"), &json!(true), &json!(true), &json!([])));
        assert_eq!(app.root(zone)["children"][0]["count"], json!(1));
        assert_eq!(read(&id), 404);
        for (path, body) in [
            ("/api/vaults/unprotect", json!({ "id": id })),
            ("/api/vaults/hide", json!({ "id": id, "name": true })),
            (&*format!("/api/items/{id}/title"), json!({ "title": "x" })),
            ("/api/items/list", json!({ "query": { "folderId": id, "text": "", "sort": "name" }, "offset": 0, "limit": 20 })),
        ] {
            assert_eq!(app.ask(path, body).status, 404, "{path}");
        }
        // Among others that are picked, it is the one left out.
        let other = app.items(&folder)[1]["id"].clone();
        assert_eq!(app.post("/api/tags/assign", json!({ "ids": [id, other], "tags": ["lake"] }))["tagged"], json!(1));
        assert_eq!(app.post("/api/tags/of", json!({ "ids": [id, other] }))["total"], json!(1));
        app.post("/api/tags/remove", json!({ "ids": [id, other], "tag": "lake" }));
        app.post("/api/jobs/export", json!({ "itemIds": [id, other], "path": export }));
        let job = app.last_job();
        assert_eq!((&job["done"], &job["failed"]), (&json!(1), &json!(1)));

        assert!(!app.unlocks(&lock, "not it") && app.unlocks(&lock, "own"));
        app.post("/api/vaults/hide", json!({ "id": id, "name": true, "tags": false }));
        assert_eq!(app.post("/api/protected/zone-password", json!({ "zone": lock, "current": "own", "new": "other" }))["ok"], json!(true));
        app.post("/api/lock", json!({ "zone": lock }));
        let item = app.items(&folder).into_iter().find(|item| item["locked"] == json!(true)).unwrap();
        assert_eq!((&item["name"], &item["nameHidden"], &item["tags"]), (&json!(""), &json!(true), &json!(["sea"])));
        assert!(!app.unlocks(&lock, "own") && app.unlocks(&lock, "other"));

        // Moved and deleted as a file, even locked.
        app.post("/api/lock", json!({ "zone": lock }));
        let moved = app.post("/api/jobs/move", json!({ "itemIds": [id], "folderId": format!("zone-{zone}") }));
        assert_eq!((&moved["result"]["items"][0]["to"], &moved["result"]["folders"]), (&json!(id), &json!([])));
        app.post("/api/jobs/delete", json!({ "itemIds": [id] }));
        assert_eq!(app.last_job()["done"], json!(1));
        assert!(!app.unlocks(&lock, "other"), "it is in the trash");
        let trash = app.get(&format!("/api/trash?zone={zone}"));
        assert_eq!((&trash[0]["kind"], &trash[0]["vault"], &trash[0]["name"], &trash[0]["tags"]), (&json!("item"), &json!(true), &json!(""), &json!(["sea"])));
        app.post("/api/trash/restore", json!({ "zone": zone, "id": trash[0]["id"] }));

        app.post("/api/lock", json!({}));
        assert_eq!(app.post("/api/unlock-all", json!({ "password": "throwaway" }))["ok"], json!(true));
        app.post("/api/vaults/unprotect", json!({ "id": id }));
        let job = app.last_job();
        assert_eq!((&job["kind"], &job["problem"]), (&json!("unprotect"), &Value::Null));
        let item = app.items("root").into_iter().find(|item| item["id"] == job["folderId"]).unwrap();
        assert_eq!((&item["name"], &item["tags"], &item["vault"]), (&json!("a.txt"), &json!(["sea"]), &Value::Null));
        assert_eq!(app.library.join("Public/a.txt").exists(), zone == "public");
        assert!(!app.unlocks(&lock, "other"));
    }
}
