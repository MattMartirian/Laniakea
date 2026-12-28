//! What version 0.1.0 left on a disk opens in this one: a library and a backup, made by the programs of that version
//! while the test runs. They are not kept in the repository because an encrypted zone never belongs there, not even a
//! throwaway one. `LANIAKEA_V010` points at the folder with those programs, built from the tag `v0.1.0`; without it the
//! test skips, and in CI it fails.

use std::io::{BufRead, BufReader};
use std::net::SocketAddr;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use std::{env, fs};

use serde_json::{Value, json};

mod common;
use common::{Reply, call, fetch, open};

const MASTER: &str = "throwaway-master";
const HIDDEN: &str = "throwaway-hidden";

struct App {
    addr: SocketAddr,
    cookie: String,
}

impl App {
    fn post(&self, path: &str, body: Value) -> Reply {
        let reply = call(self.addr, "POST", &format!("/api{path}"), Some(&self.cookie), Some(&body));
        assert_eq!(reply.status, 200, "{path}: {:?}", reply.body);
        reply
    }

    fn wait(&self, path: &str, over: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..600 {
            let now = call(self.addr, "GET", &format!("/api{path}"), Some(&self.cookie), None).body;
            if over(&now) {
                return now;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("{path} does not end");
    }

    fn jobs_done(&self) {
        let jobs = self.wait("/jobs", |jobs| jobs.as_array().is_some_and(|jobs| jobs.iter().all(|j| j["finished"] == json!(true))));
        assert!(jobs.as_array().unwrap().iter().all(|j| j["failed"] == json!(0)), "{jobs}");
    }

    fn unlock(&self, zone: &str, password: &str) {
        assert_eq!(self.post("/unlock", json!({ "zone": zone, "password": password })).body["ok"], json!(true), "{zone}");
    }

    fn items(&self, folder: &str) -> Vec<Value> {
        let query = json!({ "folderId": folder, "text": "", "tags": [], "anyTags": [], "sort": "name", "deep": true });
        self.post("/items/list", json!({ "query": query, "offset": 0, "limit": 50 })).body["items"].as_array().unwrap().clone()
    }

    fn picture(&self, id: &str) -> Vec<u8> {
        let (status, _, bytes) = fetch(self.addr, &format!("/api/items/{id}/file"), &self.cookie, "");
        assert_eq!(status, 200);
        bytes
    }
}

/// The service of 0.1.0, running as its own program.
struct Old(Child);

impl Drop for Old {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start_old(programs: &Path, home: &Path) -> (Old, App) {
    let program = |name: &str| programs.join(format!("{name}{}", env::consts::EXE_SUFFIX));
    let child = Command::new(program("laniakea-service"))
        .env("LANIAKEA_HOME", home)
        .env("LANIAKEA_WORKER", program("laniakea-worker"))
        .env("LANIAKEA_GUARDIAN", program("laniakea-guardian"))
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut old = Old(child);
    let url =
        BufReader::new(old.0.stdout.take().unwrap()).lines().map_while(Result::ok).find_map(|l| l.strip_prefix("Open once: ").map(str::to_owned)).unwrap();
    let (host, path) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
    let addr = host.parse().unwrap();
    let cookie = call(addr, "GET", &format!("/{path}"), None, None).cookie.unwrap();
    (old, App { addr, cookie })
}

fn png(shade: u8) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_fn(300, 200, |x, y| image::Rgb([shade, x as u8, y as u8])).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// In each zone: a folder with a picture that has a title and a tag.
fn check(app: &App) {
    app.unlock("private", MASTER);
    app.unlock("hidden", HIDDEN);
    for (n, zone) in ["public", "private", "hidden"].iter().enumerate() {
        let items = app.items(&format!("zone-{zone}"));
        assert_eq!(items.len(), 1, "{zone}: {items:?}");
        let item = &items[0];
        assert_eq!((&item["title"], &item["name"], &item["width"]), (&json!(format!("Title in {zone}")), &json!("picture.png"), &json!(300)));
        assert!(item["tags"].to_string().contains(&format!("tag-{zone}")), "{item}");
        let id = item["id"].as_str().unwrap();
        assert!(app.picture(id) == png(n as u8), "{zone}: other bytes");
        assert_eq!(fetch(app.addr, &format!("/api/items/{id}/thumb"), &app.cookie, "").0, 200);
        let tree = call(app.addr, "GET", "/api/tree", Some(&app.cookie), None).body.to_string();
        assert!(tree.contains(&format!("Folder in {zone}")), "{tree}");
    }
}

#[test]
fn a_library_and_a_backup_of_0_1_0_open_as_they_were() {
    let Some(programs) = env::var_os("LANIAKEA_V010") else {
        assert!(env::var_os("CI").is_none(), "CI must build v0.1.0 and set LANIAKEA_V010");
        eprintln!("LANIAKEA_V010 is not set: skipping");
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let (home, library, backup) = (tmp.path().join("home"), tmp.path().join("library"), tmp.path().join("copy.lkbackup"));
    let part = json!({ "structure": true, "files": true });
    {
        let (_old, app) = start_old(Path::new(&programs), &home);
        app.post("/setup", json!({ "path": library, "masterPassword": MASTER, "hiddenPassword": HIDDEN, "masterUnlocksSingle": true }));
        app.unlock("private", MASTER);
        app.unlock("hidden", HIDDEN);
        for (n, zone) in ["public", "private", "hidden"].iter().enumerate() {
            let folder = app.post("/folders", json!({ "parentId": format!("zone-{zone}"), "name": format!("Folder in {zone}") })).body["id"].clone();
            let source = tmp.path().join("picture.png");
            fs::write(&source, png(n as u8)).unwrap();
            app.post("/jobs/import", json!({ "folderId": folder, "paths": [source], "mode": "copy" }));
            app.jobs_done();
            let id = app.items(&format!("zone-{zone}"))[0]["id"].as_str().unwrap().to_owned();
            app.post(&format!("/items/{id}/title"), json!({ "title": format!("Title in {zone}") }));
            app.post("/tags/assign", json!({ "ids": [id], "tags": [format!("tag-{zone}")] }));
        }
        let parts = json!({ "settings": true, "public": part, "private": part, "hidden": part });
        app.post("/backup", json!({ "path": backup, "password": MASTER, "parts": parts, "window": "{}" }));
        let end = app.wait("/backup", |p| p["finished"] == json!(true));
        assert!(end["problem"].is_null(), "{end}");
        app.post("/lock", json!({}));
    }

    {
        let (_runtime, addr, cookie) = open(&home.join("service"), &home.join("Library"));
        let app = App { addr, cookie };
        check(&app);
        // And it can go on being used: what this version writes sits beside what that one wrote.
        app.post("/jobs/import", json!({ "folderId": "zone-private", "paths": [tmp.path().join("picture.png")], "mode": "copy" }));
        app.jobs_done();
        assert_eq!(app.items("zone-private").len(), 2);
    }

    let other = tmp.path().join("another computer");
    let (_runtime, addr, cookie) = open(&other, &other.join("default"));
    let app = App { addr, cookie };
    let started = app.post("/backup/restore", json!({ "path": backup, "password": MASTER, "into": "folder", "folder": tmp.path().join("restored") }));
    assert_eq!(started.body["ok"], json!(true), "{:?}", started.body);
    let end = app.wait("/backup", |p| p["finished"] == json!(true));
    assert!(end["problem"].is_null(), "{end}");
    check(&app);
}
