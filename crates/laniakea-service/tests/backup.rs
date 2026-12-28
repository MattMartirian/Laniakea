//! Backup and restore over HTTP, with the real key guardian: what is backed up comes back on a computer that has never
//! seen the library, and only with the master password.

use std::fs;
use std::net::SocketAddr;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

mod common;
use common::{Reply, call, files_under, open};

struct App {
    addr: SocketAddr,
    cookie: String,
    _runtime: tokio::runtime::Runtime,
}

impl App {
    fn start(home: &Path) -> App {
        let (runtime, addr, cookie) = open(home, &home.join("default"));
        App { addr, cookie, _runtime: runtime }
    }

    fn post(&self, path: &str, body: Value) -> Reply {
        call(self.addr, "POST", path, Some(&self.cookie), Some(&body))
    }

    fn get(&self, path: &str) -> Value {
        call(self.addr, "GET", path, Some(&self.cookie), None).body
    }

    /// Waits for a job or a backup to end and answers with how it did.
    fn wait(&self, path: &str, over: impl Fn(&Value) -> bool) -> Value {
        let started = Instant::now();
        loop {
            let now = self.get(path);
            if over(&now) {
                return now;
            }
            assert!(started.elapsed() < Duration::from_secs(60), "{now}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait_backup(&self) -> Value {
        self.wait("/api/backup", |p| p["finished"] == json!(true))
    }

    fn unlocks(&self, zone: &str, password: &str) -> bool {
        self.post("/api/unlock", json!({ "zone": zone, "password": password })).body["ok"] == json!(true)
    }
}

fn whole() -> Value {
    let zone = json!({ "structure": true, "files": true });
    json!({ "settings": true, "public": zone, "private": zone, "hidden": zone })
}

/// A service with a library that has a Public file and a folder in Private, which is left locked.
fn with_library(home: &Path) -> App {
    let app = App::start(home);
    let made = app.post(
        "/api/setup",
        json!({ "path": home.join("library"), "masterPassword": "throwaway", "hiddenPassword": "throwaway-hidden", "masterUnlocksSingle": true }),
    );
    assert_eq!(made.status, 200, "{:?}", made.body);
    let note = home.join("canary-note.txt");
    fs::write(&note, vec![5u8; 6_000_000]).unwrap();
    app.post("/api/jobs/import", json!({ "folderId": "zone-public", "paths": [note], "mode": "copy" }));
    app.wait("/api/jobs", |jobs| jobs[0]["finished"] == json!(true));
    assert!(app.unlocks("private", "throwaway"));
    assert_eq!(app.post("/api/folders", json!({ "parentId": "zone-private", "name": "canary-folder" })).status, 200);
    app.post("/api/lock", json!({}));
    app
}

#[test]
fn a_backup_restores_on_a_computer_that_has_never_seen_the_library() {
    let tmp = tempfile::tempdir().unwrap();
    let app = with_library(&tmp.path().join("old"));
    let file = tmp.path().join("copy.lkbackup");
    app.post("/api/delete-policy", json!({ "zone": "hidden", "on": true }));

    let ask = |password: &str| app.post("/api/backup", json!({ "path": file, "password": password, "parts": whole(), "window": "{\"theme\":\"sand\"}" }));
    assert_eq!(ask("wrong").body, json!({ "ok": false }));
    assert!(!file.exists() && app.get("/api/backup").is_null());
    assert_eq!(ask("throwaway").body, json!({ "ok": true }));
    let end = app.wait_backup();
    assert_eq!((&end["error"], &end["unread"]), (&Value::Null, &json!([])));

    // One file, with nothing readable in it, and nothing left behind in the library.
    let bytes = fs::read(&file).unwrap();
    assert!(!bytes.windows(6).any(|w| w == b"canary"));
    let mut left = Vec::new();
    files_under(tmp.path(), &mut left);
    assert!(!left.iter().any(|p| p.to_string_lossy().contains(".part") || p.to_string_lossy().contains("backup-copy")));

    let new = App::start(&tmp.path().join("new"));
    assert_eq!(new.post("/api/backup/inspect", json!({ "path": file, "password": "throwaway-hidden" })).body["ok"], json!(false));
    let info = new.post("/api/backup/inspect", json!({ "path": file, "password": "throwaway" })).body;
    assert_eq!(info["info"]["parts"], whole());
    let folder = tmp.path().join("new").join("library");
    assert_eq!(new.post("/api/backup/restore", json!({ "path": file, "password": "throwaway", "folder": folder })).body, json!({ "ok": true }));
    let end = new.wait_backup();
    assert_eq!((&end["error"], &end["window"]), (&Value::Null, &json!("{\"theme\":\"sand\"}")));

    let status = new.get("/api/status");
    assert_eq!((&status["setUp"], &status["permanentDelete"]["hidden"]), (&json!(true), &json!(true)));
    assert_eq!(fs::read(folder.join("Public/canary-note.txt")).unwrap().len(), 6_000_000);
    assert!(!new.unlocks("hidden", "wrong") && new.unlocks("hidden", "throwaway-hidden") && new.unlocks("private", "throwaway"));
    assert!(new.get("/api/tree").to_string().contains("canary-folder"));
}

#[test]
fn a_zone_that_was_left_out_comes_back_empty_and_the_master_opens_it() {
    let tmp = tempfile::tempdir().unwrap();
    let app = with_library(&tmp.path().join("old"));
    let file = tmp.path().join("public.lkbackup");
    let parts = json!({ "settings": false, "public": { "structure": true, "files": false }, "private": { "structure": false, "files": false }, "hidden": { "structure": false, "files": false } });
    app.post("/api/backup", json!({ "path": file, "password": "throwaway", "parts": parts }));
    assert_eq!(app.wait_backup()["error"], Value::Null);

    // Into the same app: it changes to the restored library, and the first one stays as it was.
    let folder = tmp.path().join("again");
    app.post("/api/backup/restore", json!({ "path": file, "password": "throwaway", "folder": folder }));
    assert_eq!(app.wait_backup()["error"], Value::Null);
    assert_eq!(app.get("/api/status")["library"], json!(folder));
    assert!(!folder.join("Public/canary-note.txt").exists());
    assert!(app.unlocks("private", "throwaway") && app.unlocks("hidden", "throwaway"));
    assert!(!app.get("/api/tree").to_string().contains("canary-folder"));
    assert!(tmp.path().join("old/library/Public/canary-note.txt").is_file());
}

#[test]
fn what_cannot_be_done_is_refused_before_touching_anything() {
    let tmp = tempfile::tempdir().unwrap();
    let app = with_library(&tmp.path().join("old"));
    let library = tmp.path().join("old").join("library");
    let ask = |path: &Path, parts: Value| app.post("/api/backup", json!({ "path": path, "password": "throwaway", "parts": parts })).body["error"].clone();
    assert_eq!(ask(&library.join("Public").join("x.lkbackup"), whole()), "backup_inside_library");
    assert_eq!(ask(Path::new("relative.lkbackup"), whole()), "invalid_path");
    let nothing = json!({ "structure": false, "files": false });
    assert_eq!(ask(&tmp.path().join("x"), json!({ "settings": false, "public": nothing, "private": nothing, "hidden": nothing })), "backup_nothing_picked");

    let file = tmp.path().join("copy.lkbackup");
    app.post("/api/backup", json!({ "path": file, "password": "throwaway", "parts": whole() }));
    assert_eq!(app.wait_backup()["error"], Value::Null);
    let restore = |path: &Path, folder: &Path| app.post("/api/backup/restore", json!({ "path": path, "password": "throwaway", "folder": folder }));
    assert_eq!(restore(&file, &library).body["error"], "folder_not_empty");
    let note = tmp.path().join("old/canary-note.txt");
    assert_eq!(restore(&note, &tmp.path().join("r")).body["error"], "backup_damaged");

    // Damaged near its end, past what is read to start with: found out while checking, before a single file is written.
    let mut bytes = fs::read(&file).unwrap();
    let at = bytes.len() - 100;
    bytes[at] ^= 1;
    fs::write(&file, bytes).unwrap();
    assert_eq!(restore(&file, &tmp.path().join("r")).body, json!({ "ok": true }));
    assert_eq!(app.wait_backup()["error"], "backup_damaged");
    assert!(!tmp.path().join("r").exists());
    assert_eq!(app.get("/api/status")["library"], json!(library));
}

impl App {
    /// Imports a text file with that content into the root of a zone, which has to be open.
    fn put(&self, home: &Path, zone: &str, name: &str, content: &str) {
        let source = home.join(name);
        fs::write(&source, content).unwrap();
        self.post("/api/jobs/import", json!({ "folderId": format!("zone-{zone}"), "paths": [source], "mode": "move" }));
        self.wait("/api/jobs", |jobs| jobs.as_array().unwrap().iter().all(|job| job["finished"] == json!(true)));
    }

    fn names(&self, zone: &str) -> Vec<String> {
        let query = json!({ "folderId": format!("zone-{zone}"), "text": "", "tags": [], "anyTags": [], "sort": "name", "deep": true });
        let page = self.post("/api/items/list", json!({ "query": query, "offset": 0, "limit": 20 })).body;
        let mut names: Vec<String> = page["items"].as_array().into_iter().flatten().map(|item| item["name"].as_str().unwrap().to_owned()).collect();
        names.sort();
        names
    }

    fn restore(&self, file: &Path, into: &str, current: Option<&str>) -> Value {
        self.post("/api/backup/restore", json!({ "path": file, "password": "throwaway", "into": into, "currentPassword": current })).body
    }
}

/// A backup of a library with a file in each protected zone, and another library, with other passwords, to bring it to.
fn a_backup_and_another_library(tmp: &Path) -> (std::path::PathBuf, App) {
    let app = with_library(&tmp.join("old"));
    assert!(app.unlocks("private", "throwaway") && app.unlocks("hidden", "throwaway-hidden"));
    app.put(tmp, "private", "p.txt", "from the backup");
    app.put(tmp, "hidden", "h.txt", "the same");
    let file = tmp.join("copy.lkbackup");
    app.post("/api/backup", json!({ "path": file, "password": "throwaway", "parts": whole(), "window": "{}" }));
    assert_eq!(app.wait_backup()["error"], Value::Null);
    app.post("/api/backup/dismiss", json!({}));

    let home = tmp.join("other");
    let other = App::start(&home);
    other.post("/api/setup", json!({ "path": home.join("library"), "masterPassword": "another", "masterUnlocksSingle": true }));
    assert!(other.unlocks("private", "another") && other.unlocks("hidden", "another"));
    other.put(tmp, "private", "p.txt", "from here");
    other.put(tmp, "hidden", "h.txt", "the same");
    other.put(tmp, "public", "mine.txt", "mine");
    (file, other)
}

#[test]
fn a_backup_joins_the_current_library_whatever_their_passwords_are() {
    let tmp = tempfile::tempdir().unwrap();
    let (file, app) = a_backup_and_another_library(tmp.path());
    // Neither the backup's password nor a wrong one is enough to touch this library.
    assert_eq!(app.restore(&file, "merge", None), json!({ "ok": false }));
    assert_eq!(app.restore(&file, "merge", Some("wrong")), json!({ "ok": false }));
    assert_eq!(app.restore(&file, "merge", Some("another")), json!({ "ok": true }));
    let end = app.wait_backup();
    assert_eq!((&end["error"], &end["window"]), (&Value::Null, &Value::Null));
    assert_eq!(end["merged"], json!({ "added": 2, "renamed": 1, "same": 1, "failed": 0 }));

    // The zones closed, and open with the passwords of this library.
    assert_eq!((app.names("private"), app.names("public")), (vec![], vec!["canary-note.txt".to_owned(), "mine.txt".to_owned()]));
    assert!(!app.unlocks("hidden", "throwaway-hidden") && app.unlocks("hidden", "another") && app.unlocks("private", "another"));
    assert_eq!((app.names("private"), app.names("hidden")), (vec!["p (2).txt".to_owned(), "p.txt".to_owned()], vec!["h.txt".to_owned()]));
    assert!(app.get("/api/tree").to_string().contains("canary-folder"));
    let library = tmp.path().join("other").join("library");
    assert!(!fs::read_dir(&library).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().starts_with(".laniakea")));
}

#[test]
fn a_backup_takes_the_place_of_the_current_library_only_with_its_password_and_if_it_is_whole() {
    let tmp = tempfile::tempdir().unwrap();
    let (file, app) = a_backup_and_another_library(tmp.path());
    let library = tmp.path().join("other").join("library");
    assert_eq!(app.restore(&file, "replace", None), json!({ "ok": false }));
    let inside = library.join("Public").join("copy.lkbackup");
    fs::copy(&file, &inside).unwrap();
    assert_eq!(app.restore(&inside, "replace", Some("another"))["error"], "backup_would_be_deleted");
    fs::remove_file(inside).unwrap();

    let damaged = tmp.path().join("damaged.lkbackup");
    let mut bytes = fs::read(&file).unwrap();
    let at = bytes.len() - 100;
    bytes[at] ^= 1;
    fs::write(&damaged, bytes).unwrap();
    assert_eq!(app.restore(&damaged, "replace", Some("another")), json!({ "ok": true }));
    assert_eq!(app.wait_backup()["error"], "backup_damaged");
    app.post("/api/backup/dismiss", json!({}));
    assert_eq!((app.names("public"), app.names("private")), (vec!["mine.txt".to_owned()], vec!["p.txt".to_owned()]), "nothing changed, not even what was open");

    fs::write(library.join("notes of mine.txt"), "not the library's").unwrap();
    assert_eq!(app.restore(&file, "replace", Some("another")), json!({ "ok": true }));
    let end = app.wait_backup();
    assert_eq!((&end["error"], &end["window"], &end["merged"]), (&Value::Null, &json!("{}"), &Value::Null));
    assert_eq!(app.get("/api/status")["library"], json!(library));
    assert_eq!(app.names("public"), ["canary-note.txt"]);
    assert!(!app.unlocks("private", "another") && app.unlocks("private", "throwaway") && app.unlocks("hidden", "throwaway-hidden"));
    assert_eq!((app.names("private"), app.names("hidden")), (vec!["p.txt".to_owned()], vec!["h.txt".to_owned()]));
    assert!(!library.join("Public/mine.txt").exists() && library.join("notes of mine.txt").is_file());
    let mut names: Vec<String> = fs::read_dir(&library).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.retain(|name| name.starts_with(".laniakea"));
    assert!(names.is_empty(), "{names:?}");
}
