//! A clean install, end to end over HTTP: no settings file, no library. The service starts, reports that
//! setup is needed, the wizard's calls create the library, and from then on setup is closed and the zones
//! open with the passwords chosen. Everything lives in temporary folders with throwaway passwords.

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;

use laniakea_service::{Options, start};
use serde_json::{Value, json};

struct Reply {
    status: u16,
    cookie: Option<String>,
    body: Value,
}

/// One HTTP/1.1 request on a fresh connection, as the desktop window would send it.
fn call(addr: SocketAddr, method: &str, path: &str, cookie: Option<&str>, body: Option<&Value>) -> Reply {
    let payload = body.map(|b| b.to_string()).unwrap_or_default();
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
    if let Some(cookie) = cookie {
        head += &format!("Cookie: {cookie}\r\n");
    }
    if body.is_some() {
        head += &format!("Origin: http://{addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n", payload.len());
    }
    let mut stream = TcpStream::connect(addr).unwrap();
    stream.write_all(format!("{head}\r\n{payload}").as_bytes()).unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (headers, body) = text.split_once("\r\n\r\n").unwrap();
    let status = headers.split_whitespace().nth(1).unwrap().parse().unwrap();
    let cookie = headers
        .lines()
        .find_map(|l| l.strip_prefix("set-cookie: ").or_else(|| l.strip_prefix("Set-Cookie: ")))
        .and_then(|c| c.split(';').next())
        .map(str::to_owned);
    Reply { status, cookie, body: serde_json::from_str(body.trim()).unwrap_or(Value::Null) }
}

/// Starts a service on its own runtime and opens a session the way the desktop window does.
fn open(config_dir: &Path, default_library: &Path) -> (tokio::runtime::Runtime, SocketAddr, String) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let running = runtime
        .block_on(start(Options { config_dir: config_dir.to_owned(), default_library: default_library.to_owned() }))
        .unwrap();
    let token = running.launch_url.split("token=").nth(1).unwrap().to_owned();
    let reply = call(running.addr, "GET", &format!("/launch?token={token}"), None, None);
    (runtime, running.addr, reply.cookie.expect("a session cookie"))
}

fn files_under(path: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(path).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() { files_under(&path, out) } else { out.push(path) }
    }
}

#[test]
fn a_clean_install_is_set_up_through_the_wizard_calls_and_then_closes() {
    let tmp = tempfile::tempdir().unwrap();
    let config = tmp.path().join("service");
    let library = tmp.path().join("chosen").join("files");
    let (runtime, addr, session) = open(&config, &tmp.path().join("default"));
    let session = session.as_str();

    // First run: nothing is configured.
    let status = call(addr, "GET", "/api/status", Some(session), None).body;
    assert_eq!(status["library"], Value::Null);
    assert_eq!(status["setUp"], false);

    // The folder check passes for a folder that does not exist yet, and changes nothing.
    let path = library.to_string_lossy().into_owned();
    let check = call(addr, "POST", "/api/setup/check", Some(session), Some(&json!({ "path": path })));
    assert_eq!(check.status, 200);
    assert_eq!((check.body["empty"].clone(), check.body["writable"].clone(), check.body["enoughSpace"].clone()), (json!(true), json!(true), json!(true)));
    assert!(!library.exists());

    // A bad request is refused with a short code and leaves nothing behind.
    let bad = call(addr, "POST", "/api/setup", Some(session), Some(&json!({ "path": path, "masterPassword": "", "masterUnlocksSingle": true })));
    assert_eq!((bad.status, bad.body["error"].clone()), (400, json!("invalid_password")));
    assert!(!library.exists());

    // The real setup.
    let made = call(
        addr,
        "POST",
        "/api/setup",
        Some(session),
        Some(&json!({ "path": path, "masterPassword": "canary-master-secret", "hiddenPassword": "canary-hidden-secret", "masterUnlocksSingle": true })),
    );
    assert_eq!(made.status, 200, "{:?}", made.body);
    let status = call(addr, "GET", "/api/status", Some(session), None).body;
    assert_eq!(status["setUp"], true);
    assert_eq!(Path::new(status["library"].as_str().unwrap()), library);

    // Setup is closed now: it cannot be run again over the library, nor probed.
    let again = call(addr, "POST", "/api/setup", Some(session), Some(&json!({ "path": path, "masterPassword": "other", "masterUnlocksSingle": true })));
    assert_eq!((again.status, again.body["error"].clone()), (409, json!("already_set_up")));
    let probe = call(addr, "POST", "/api/setup/check", Some(session), Some(&json!({ "path": path })));
    assert_eq!(probe.status, 409);

    // The zones open as chosen: Private with the master, Hidden with its own password or the master, and
    // a wrong password opens nothing.
    let unlock = |zone: &str, password: &str| call(addr, "POST", "/api/unlock", Some(session), Some(&json!({ "zone": zone, "password": password }))).body["ok"].clone();
    assert_eq!(unlock("private", "canary-master-secret"), json!(true));
    assert_eq!(unlock("hidden", "canary-hidden-secret"), json!(true));
    assert_eq!(unlock("hidden", "canary-master-secret"), json!(true));
    assert_eq!(unlock("private", "wrong"), json!(false));
    call(addr, "POST", "/api/lock", Some(session), Some(&json!({})));

    // The delete policy is saved per zone and read back by the status call.
    let status = call(addr, "GET", "/api/status", Some(session), None).body;
    assert_eq!(status["permanentDelete"], json!({ "public": false, "private": false, "hidden": false }));
    let set = call(addr, "POST", "/api/delete-policy", Some(session), Some(&json!({ "zone": "private", "on": true })));
    assert_eq!(set.body, json!({ "public": false, "private": true, "hidden": false }));
    assert_eq!(call(addr, "GET", "/api/status", Some(session), None).body["permanentDelete"]["private"], json!(true));
    call(addr, "POST", "/api/delete-policy", Some(session), Some(&json!({ "zone": "private", "on": false })));

    // A zone's trash is as out of reach as the zone: a locked one is not found, an open one answers.
    let trash = |zone: &str| call(addr, "GET", &format!("/api/trash?zone={zone}"), Some(session), None);
    assert_eq!(trash("private").status, 404);
    assert_eq!(trash("public").body, json!([]));
    assert_eq!(unlock("private", "canary-master-secret"), json!(true));
    assert_eq!(trash("private").body, json!([]));
    let gone = call(addr, "POST", "/api/trash/restore", Some(session), Some(&json!({ "zone": "private", "id": "0".repeat(32) })));
    assert_eq!(gone.status, 404);
    assert_eq!(call(addr, "POST", "/api/trash/empty", Some(session), Some(&json!({ "zone": "public" }))).body["purged"], json!(0));
    // The tag setting defaults to following renames on unlock and can be switched to asking.
    assert_eq!(call(addr, "GET", "/api/status", Some(session), None).body["tagSync"], json!("auto"));
    assert_eq!(call(addr, "POST", "/api/tags/sync-mode", Some(session), Some(&json!({ "mode": "ask" }))).body, json!("ask"));
    assert_eq!(call(addr, "GET", "/api/status", Some(session), None).body["tagSync"], json!("ask"));
    assert_eq!(call(addr, "GET", "/api/tags/pending", Some(session), None).body, json!([]));
    call(addr, "POST", "/api/tags/sync-mode", Some(session), Some(&json!({ "mode": "auto" })));
    // A move answers with what moved (nothing here) and undoing one reaches only zones that are open.
    let moved = call(addr, "POST", "/api/items/move", Some(session), Some(&json!({ "ids": ["0".repeat(32)], "folderId": "zone-public" })));
    assert_eq!((moved.body["moved"].clone(), moved.body["items"].clone()), (json!(0), json!([])));
    let undo = |zone: &str| call(addr, "POST", "/api/items/undo-move", Some(session), Some(&json!({ "moves": [], "newTags": [{ "zone": zone, "names": ["x"] }] })));
    assert_eq!(undo("private").body["moved"], json!(0));
    call(addr, "POST", "/api/lock", Some(session), Some(&json!({})));
    assert_eq!(undo("private").status, 404, "a locked zone's tags cannot be touched");
    assert_eq!(call(addr, "POST", "/api/trash/restore", Some(session), Some(&json!({ "zone": "private", "id": "0".repeat(32) }))).status, 404);
    assert_eq!(call(addr, "POST", "/api/tags/pending/resolve", Some(session), Some(&json!({ "zone": "private", "id": "0".repeat(32), "join": true }))).status, 404);

    // No password is on disk, in the library or in the settings file.
    let mut files = Vec::new();
    files_under(tmp.path(), &mut files);
    assert!(files.iter().any(|f| f.ends_with("config.json")));
    for file in &files {
        let bytes = fs::read(file).unwrap();
        for secret in [&b"canary-master"[..], b"canary-hidden"] {
            assert!(!bytes.windows(secret.len()).any(|w| w == secret), "{}", file.display());
        }
    }
    drop(runtime);

    // A restart finds the library from the settings file and does not ask again.
    let (_runtime, addr, session) = open(&config, &tmp.path().join("default"));
    let status = call(addr, "GET", "/api/status", Some(&session), None).body;
    assert_eq!(status["setUp"], true);
}

#[test]
fn setup_needs_a_session_and_refuses_a_folder_in_use() {
    let tmp = tempfile::tempdir().unwrap();
    let (_runtime, addr, session) = open(&tmp.path().join("service"), &tmp.path().join("default"));
    let used = tmp.path().join("used");
    fs::create_dir(&used).unwrap();
    fs::write(used.join("photo.jpg"), b"x").unwrap();
    let body = json!({ "path": used.to_string_lossy(), "masterPassword": "throwaway", "masterUnlocksSingle": true });

    assert_eq!(call(addr, "POST", "/api/setup", None, Some(&body)).status, 401, "no session, no setup");
    let refused = call(addr, "POST", "/api/setup", Some(&session), Some(&body));
    assert_eq!((refused.status, refused.body["error"].clone()), (409, json!("folder_not_empty")));
    assert_eq!(fs::read_dir(&used).unwrap().count(), 1, "the user's files are untouched");
}

/// A request whose answer is not JSON: the raw status line and headers, and the body bytes.
fn fetch(addr: SocketAddr, path: &str, cookie: &str, extra: &str) -> (u16, String, Vec<u8>) {
    let head = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nCookie: {cookie}\r\n{extra}\r\n");
    let mut stream = TcpStream::connect(addr).unwrap();
    stream.write_all(head.as_bytes()).unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let headers = String::from_utf8_lossy(&raw[..split]).to_lowercase();
    let status = headers.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, headers, raw[split + 4..].to_vec())
}

#[test]
fn a_video_is_imported_and_served_in_byte_ranges_so_a_player_can_seek() {
    let tmp = tempfile::tempdir().unwrap();
    let (config, library) = (tmp.path().join("service"), tmp.path().join("files"));
    let (_runtime, addr, session) = open(&config, &tmp.path().join("default"));
    let session = session.as_str();
    let made = call(
        addr,
        "POST",
        "/api/setup",
        Some(session),
        Some(&json!({ "path": library.to_string_lossy(), "masterPassword": "canary-master-secret", "masterUnlocksSingle": true })),
    );
    assert_eq!(made.status, 200, "{:?}", made.body);

    // A file with the signature of an MP4 and 2000 recognisable bytes after it.
    let mut bytes = vec![0, 0, 0, 0x18, b'f', b't', b'y', b'p', b'i', b's', b'o', b'm', 0, 0, 2, 0];
    bytes.extend((0..2000u32).map(|n| (n % 251) as u8));
    let clip = tmp.path().join("clip.mp4");
    fs::write(&clip, &bytes).unwrap();
    let job = call(
        addr,
        "POST",
        "/api/jobs/import",
        Some(session),
        Some(&json!({ "folderId": "zone-public", "paths": [clip.to_string_lossy()], "mode": "copy" })),
    );
    assert_eq!(job.status, 200, "{:?}", job.body);
    let listing = || call(addr, "POST", "/api/items/list", Some(session), Some(&json!({ "query": { "folderId": "zone-public", "text": "", "tags": [], "anyTags": [], "sort": "name", "deep": false }, "offset": 0, "limit": 10 })));
    let mut page = listing();
    for _ in 0..50 {
        if page.body["total"] == json!(1) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        page = listing();
    }
    let item = page.body["items"][0].clone();
    assert_eq!((item["kind"].clone(), item["name"].clone()), (json!("video"), json!("clip.mp4")), "{:?}", page.body);
    let url = format!("/api/items/{}/file", item["id"].as_str().unwrap());

    // The whole file says it can be asked for parts.
    let (status, headers, body) = fetch(addr, &url, session, "");
    assert_eq!((status, body.len()), (200, bytes.len()));
    assert!(headers.contains("accept-ranges: bytes") && headers.contains("content-type: video/mp4"), "{headers}");

    // A part, an open-ended part, the tail, and one past the end.
    let (status, headers, body) = fetch(addr, &url, session, "Range: bytes=100-199\r\n");
    assert_eq!((status, body.as_slice()), (206, &bytes[100..200]));
    assert!(headers.contains(&format!("content-range: bytes 100-199/{}", bytes.len())), "{headers}");
    let (status, _, body) = fetch(addr, &url, session, "Range: bytes=2000-\r\n");
    assert_eq!((status, body.as_slice()), (206, &bytes[2000..]));
    let (status, _, body) = fetch(addr, &url, session, "Range: bytes=-16\r\n");
    assert_eq!((status, body.as_slice()), (206, &bytes[bytes.len() - 16..]));
    let (status, headers, _) = fetch(addr, &url, session, "Range: bytes=99999-\r\n");
    assert_eq!(status, 416);
    assert!(headers.contains(&format!("content-range: bytes */{}", bytes.len())), "{headers}");

    // What the player learns about the video is kept and listed.
    let id = item["id"].as_str().unwrap();
    let meta = call(addr, "POST", &format!("/api/items/{id}/video-meta"), Some(session), Some(&json!({ "width": 1280, "height": 534, "durationMs": 61000 })));
    assert_eq!(meta.status, 200, "{:?}", meta.body);
    let item = listing().body["items"][0].clone();
    assert_eq!((item["height"].clone(), item["duration"].clone()), (json!(534), json!(61000)));
    let nonsense = call(addr, "POST", &format!("/api/items/{id}/video-meta"), Some(session), Some(&json!({ "width": 0, "height": 534, "durationMs": 1 })));
    assert_eq!(nonsense.status, 400);

    // Marks: made, listed earliest first, renamed and deleted; nonsense is refused.
    let marks = format!("/api/items/{id}/marks");
    let late = call(addr, "POST", &marks, Some(session), Some(&json!({ "atMs": 30000, "name": "Kill 1" })));
    assert_eq!(late.status, 200, "{:?}", late.body);
    let early = call(addr, "POST", &marks, Some(session), Some(&json!({ "atMs": 4000 })));
    assert_eq!(early.status, 200);
    let list = call(addr, "GET", &marks, Some(session), None);
    assert_eq!(list.body["marks"][0]["atMs"], json!(4000));
    assert_eq!((list.body["marks"][1]["name"].clone(), list.body["marks"][0]["name"].clone()), (json!("Kill 1"), json!("")));
    let early_id = early.body["id"].as_i64().unwrap();
    let renamed = call(addr, "POST", &format!("{marks}/{early_id}/rename"), Some(session), Some(&json!({ "name": "momento epico" })));
    assert_eq!(renamed.status, 200);
    assert_eq!(call(addr, "GET", &marks, Some(session), None).body["marks"][0]["name"], json!("momento epico"));
    assert_eq!(call(addr, "POST", &marks, Some(session), Some(&json!({ "atMs": 1, "name": "a\nb" }))).status, 400);
    assert_eq!(call(addr, "POST", &format!("{marks}/999999/delete"), Some(session), Some(&json!({}))).status, 404);
    assert_eq!(call(addr, "POST", &format!("{marks}/{early_id}/delete"), Some(session), Some(&json!({}))).status, 200);
    assert_eq!(call(addr, "GET", &marks, Some(session), None).body["marks"].as_array().unwrap().len(), 1);
    // A video has no camera data, and an id that is not one is refused.
    let exif = call(addr, "GET", &format!("/api/items/{id}/exif"), Some(session), None);
    assert_eq!((exif.status, exif.body["entries"].as_array().map(Vec::len)), (200, Some(0)));
    assert_eq!(call(addr, "GET", "/api/items/nope/exif", Some(session), None).status, 404);
    assert_eq!(call(addr, "GET", "/api/items/nope/preview", Some(session), None).status, 404);
}
