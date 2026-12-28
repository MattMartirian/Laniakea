//! The canary test (GDD section 11, INV-S5): text marked in the Private and Hidden zones, put everywhere a user
//! can put text (folder name, file name, file content, title, tag, trash), must not be found anywhere on disk
//! once the zones are locked, nor after the service stops. It runs the real service, key guardian and worker
//! over HTTP, with throwaway passwords in temporary folders. It needs `LANIAKEA_WORKER` to point at the built
//! worker program, as the CI does; without it the test skips, and in CI it fails.
//!
//! What it scans: the whole library and settings folder, and the files of the operating system's temporary
//! folder that were written during the test. The marker is random per run, so no other file can match by
//! chance. It is searched as UTF-8 and as UTF-16 (both byte orders), in file contents and in file names.
//! The scanner is first checked against planted copies of the marker, because a scan that cannot find
//! anything proves nothing.
//!
//! Not covered here: the swap file and hibernation file of the operating system, which the app cannot touch.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};

mod common;
use common::{call, fetch, files_under, open};

/// Files bigger than this in the OS temporary folder are skipped; nothing of ours is that big.
const MAX_SCANNED: u64 = 32 * 1024 * 1024;
/// How deep the walk goes into the OS temporary folder.
const TEMP_DEPTH: usize = 3;

fn random_marker(prefix: &str) -> String {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).unwrap();
    format!("{prefix}-{}", bytes.iter().map(|b| format!("{b:02x}")).collect::<String>())
}

/// The marker as the bytes it would take in UTF-8 and in UTF-16 of either order.
fn needles(marker: &str) -> Vec<(&'static str, Vec<u8>)> {
    let utf16: Vec<u16> = marker.encode_utf16().collect();
    vec![
        ("utf-8", marker.as_bytes().to_vec()),
        ("utf-16le", utf16.iter().flat_map(|u| u.to_le_bytes()).collect()),
        ("utf-16be", utf16.iter().flat_map(|u| u.to_be_bytes()).collect()),
    ]
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

/// Files below `dir`, down to `depth` levels, that are newer than `since` when it is given.
fn walk(dir: &Path, depth: usize, since: Option<SystemTime>, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            if depth > 0 {
                walk(&path, depth - 1, since, out);
            }
        } else if since.is_none_or(|s| meta.modified().is_ok_and(|m| m >= s)) && meta.len() <= MAX_SCANNED {
            out.push(path);
        }
    }
}

/// Every place the marker shows up, as "file (encoding, where)". Empty means it is nowhere.
fn find(markers: &[&str], library_root: &Path, started: SystemTime) -> Vec<String> {
    let mut files = Vec::new();
    files_under(library_root, &mut files);
    let mut loose = Vec::new();
    walk(&std::env::temp_dir(), TEMP_DEPTH, Some(started), &mut loose);
    let mut hits = Vec::new();
    for path in files.into_iter().chain(loose.into_iter().filter(|p| !p.starts_with(library_root))) {
        let name = path.to_string_lossy().into_owned();
        // Unreadable files (locked by another program) cannot hold what this test wrote.
        let bytes = fs::read(&path).unwrap_or_default();
        for marker in markers {
            for (encoding, needle) in needles(marker) {
                if contains(name.as_bytes(), &needle) {
                    hits.push(format!("{name} (the file name, {encoding})"));
                }
                if contains(&bytes, &needle) {
                    hits.push(format!("{name} (its content, {encoding})"));
                }
            }
        }
    }
    hits
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in data {
        crc ^= *byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for byte in data {
        a = (a + *byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let mut body = kind.to_vec();
    body.extend(data);
    out.extend(&body);
    out.extend(crc32(&body).to_be_bytes());
}

/// A real 16 by 16 PNG that carries `marker` in a text chunk, so the marker is in the file's content.
fn png_with(marker: &str) -> Vec<u8> {
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut header = Vec::new();
    header.extend(16u32.to_be_bytes());
    header.extend(16u32.to_be_bytes());
    header.extend([8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"tEXt", format!("Comment\0{marker}").as_bytes());
    let mut raw = Vec::new();
    for _ in 0..16 {
        raw.push(0);
        raw.extend([200u8, 40, 40, 255].repeat(16));
    }
    let mut zlib = vec![0x78, 0x01, 0x01];
    zlib.extend((raw.len() as u16).to_le_bytes());
    zlib.extend((!(raw.len() as u16)).to_le_bytes());
    zlib.extend(&raw);
    zlib.extend(adler32(&raw).to_be_bytes());
    chunk(&mut out, b"IDAT", &zlib);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// Two seconds of silence whose own title is `marker`.
fn song_with(marker: &str) -> Vec<u8> {
    fn part(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = id.to_vec();
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        out.resize(out.len().next_multiple_of(2), 0);
        out
    }
    let format =
        [1u16.to_le_bytes(), 1u16.to_le_bytes()].concat().into_iter().chain(8_000u32.to_le_bytes()).chain(16_000u32.to_le_bytes()).chain([2, 0, 16, 0]);
    let title = [b"INFO".as_slice(), &part(b"INAM", format!("{marker}\0").as_bytes())].concat();
    let body = [b"WAVE".as_slice(), &part(b"fmt ", &format.collect::<Vec<u8>>()), &part(b"LIST", &title), &part(b"data", &[0; 32_000])].concat();
    part(b"RIFF", &body)
}

/// Something the app takes for a video, longer than what is sent at a time, with the marker at its end.
fn video_with(marker: &str) -> Vec<u8> {
    [b"\0\0\0\x18ftypisom\0\0\x02\0".as_slice(), &[7; 2_000_000], marker.as_bytes()].concat()
}

struct Session<'a> {
    addr: std::net::SocketAddr,
    cookie: &'a str,
}

impl Session<'_> {
    fn post(&self, path: &str, body: Value) -> common::Reply {
        call(self.addr, "POST", path, Some(self.cookie), Some(&body))
    }

    fn get(&self, path: &str) -> common::Reply {
        call(self.addr, "GET", path, Some(self.cookie), None)
    }

    /// The files of a folder, once `count` of them have been imported (an import runs as a background job).
    fn items(&self, folder: &str, count: usize) -> Vec<Value> {
        let query = json!({ "query": { "folderId": folder, "text": "", "tags": [], "anyTags": [], "sort": "name", "deep": false }, "offset": 0, "limit": 20 });
        for _ in 0..100 {
            let page = self.post("/api/items/list", query.clone());
            let items = page.body["items"].as_array().cloned().unwrap_or_default();
            if items.len() == count {
                return items;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("the import into {folder} did not finish: {}", self.get("/api/jobs").body);
    }
}

/// Puts the marker everywhere text can go in one zone and reads it back, so the zone is really in use.
fn fill_zone(s: &Session, zone: &str, root: &str, marker: &str, source: &Path) -> String {
    let folder = s.post("/api/folders", json!({ "parentId": root, "name": format!("folder-{marker}") }));
    assert_eq!(folder.status, 200, "{:?}", folder.body);
    let folder = folder.body["id"].as_str().unwrap().to_owned();

    let mut paths = Vec::new();
    for kind in ["live", "trash"] {
        let path = source.join(format!("{marker}-{kind}.png"));
        fs::write(&path, png_with(marker)).unwrap();
        paths.push(path.to_string_lossy().into_owned());
    }
    for (name, bytes) in [("song.wav", song_with(marker)), ("clip.mp4", video_with(marker))] {
        let path = source.join(format!("{marker}-{name}"));
        fs::write(&path, bytes).unwrap();
        paths.push(path.to_string_lossy().into_owned());
    }
    // Moved, not copied: the original must not be left behind in the clear.
    let job = s.post("/api/jobs/import", json!({ "folderId": folder, "paths": paths, "mode": "move" }));
    assert_eq!(job.status, 200, "{:?}", job.body);
    let items = s.items(&folder, 4);
    let live = items.iter().find(|i| i["name"].as_str().unwrap().ends_with("-live.png")).expect("the live file");
    let doomed = items.iter().find(|i| i["name"].as_str().unwrap().ends_with("-trash.png")).expect("the file for the trash");
    let (live, doomed) = (live["id"].as_str().unwrap().to_owned(), doomed["id"].as_str().unwrap().to_owned());

    assert_eq!(s.post(&format!("/api/items/{live}/title"), json!({ "title": format!("title-{marker}") })).status, 200);
    assert_eq!(s.post("/api/tags/assign", json!({ "ids": [live], "tags": [format!("tag-{marker}")] })).status, 200);

    // The zone really holds the file: it comes back readable, with its thumbnail.
    let (status, _, body) = fetch(s.addr, &format!("/api/items/{live}/file"), s.cookie, "");
    assert_eq!(status, 200);
    assert!(contains(&body, marker.as_bytes()), "the sealed file must read back as it went in");
    let (status, _, thumb) = fetch(s.addr, &format!("/api/items/{live}/thumb"), s.cookie, "");
    assert_eq!((status, thumb.is_empty()), (200, false), "{zone} thumbnail");

    // What the app learns about a song and a video, and what the user adds to them.
    let of_kind = |kind: &str| items.iter().find(|i| i["kind"] == json!(kind)).expect(kind)["id"].as_str().unwrap().to_owned();
    let (song, clip) = (of_kind("audio"), of_kind("video"));
    let info = s.get(&format!("/api/items/{song}/audio-info"));
    assert!(info.body.to_string().contains(marker), "{:?}", info.body);
    assert_eq!(s.post(&format!("/api/items/{clip}/marks"), json!({ "atMs": 5, "name": marker })).status, 200);
    assert_eq!(s.post(&format!("/api/items/{clip}/eq"), json!({ "settings": { "name": marker } })).status, 200);
    assert_eq!(s.post(&format!("/api/items/{clip}/resume"), json!({ "following": true, "atMs": 5 })).status, 200);
    let whole = video_with(marker);
    let (status, _, body) = fetch(s.addr, &format!("/api/items/{clip}/file"), s.cookie, "");
    assert!((status, &body) == (200, &whole), "the whole video: {status}, {} bytes", body.len());
    let (status, head, body) = fetch(s.addr, &format!("/api/items/{clip}/file"), s.cookie, "Range: bytes=1999990-\r\n");
    assert_eq!((status, body.as_slice()), (206, &whole[1_999_990..]));
    assert!(head.to_lowercase().contains(&format!("content-range: bytes 1999990-{}/{}", whole.len() - 1, whole.len())), "{head}");

    // One file goes to the zone's own trash, which must be as sealed as the zone.
    assert_eq!(s.post("/api/jobs/delete", json!({ "itemIds": [doomed] })).status, 200);
    let mut trashed = 0;
    for _ in 0..100 {
        trashed = s.get(&format!("/api/trash?zone={zone}")).body.as_array().map_or(0, Vec::len);
        if trashed == 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(trashed, 1, "the {zone} trash holds the deleted file");
    clip
}

#[test]
fn text_marked_in_the_protected_zones_is_nowhere_on_disk_once_they_are_locked() {
    // Imports decode through the real worker; without it every import fails and the test would prove nothing.
    // Outside CI that is a skip with a message, like the core's real-worker test; in CI it is a failure.
    if !std::env::var_os("LANIAKEA_WORKER").is_some_and(|p| Path::new(&p).is_file()) {
        assert!(std::env::var_os("CI").is_none(), "CI must build the worker and set LANIAKEA_WORKER");
        eprintln!("LANIAKEA_WORKER is not set: skipping the canary test (cargo build -p laniakea-worker, then set it)");
        return;
    }
    let started = SystemTime::now() - Duration::from_secs(2);
    let tmp = tempfile::tempdir().unwrap();
    let (config, library, source) = (tmp.path().join("service"), tmp.path().join("files"), tmp.path().join("source"));
    fs::create_dir(&source).unwrap();
    let (private, hidden, own) = (random_marker("priv"), random_marker("hidn"), random_marker("ownp"));

    // The scanner has to find a planted marker in each encoding, in a name and in a content, or it proves nothing.
    let control = tmp.path().join("control");
    fs::create_dir(&control).unwrap();
    for (encoding, needle) in needles(&private) {
        fs::write(control.join(format!("by-content-{encoding}")), [b"xx".as_slice(), &needle, b"yy"].concat()).unwrap();
    }
    fs::write(control.join(format!("named-{private}")), b"empty").unwrap();
    let planted = find(&[&private], tmp.path(), started);
    assert_eq!(planted.len(), 4, "the scanner must see the marker in three encodings and in a file name: {planted:?}");
    fs::remove_dir_all(&control).unwrap();

    let (runtime, addr, cookie) = open(&config, &tmp.path().join("default"));
    let s = Session { addr, cookie: &cookie };
    let made = s.post(
        "/api/setup",
        json!({ "path": library.to_string_lossy(), "masterPassword": "throwaway-master", "hiddenPassword": "throwaway-hidden", "masterUnlocksSingle": true }),
    );
    assert_eq!(made.status, 200, "{:?}", made.body);
    assert_eq!(s.post("/api/unlock", json!({ "zone": "private", "password": "throwaway-master" })).body["ok"], json!(true));
    assert_eq!(s.post("/api/unlock", json!({ "zone": "hidden", "password": "throwaway-hidden" })).body["ok"], json!(true));

    let clip = fill_zone(&s, "private", "zone-private", &private, &source);
    fill_zone(&s, "hidden", "zone-hidden", &hidden, &source);

    // A folder that was in Public and moved to a zone leaves no more there than one that was never in it.
    let folder = s.post("/api/folders", json!({ "parentId": "zone-public", "name": format!("moved-{private}") })).body["id"].clone();
    let path = source.join(format!("{private}-moved.png"));
    fs::write(&path, png_with(&private)).unwrap();
    s.post("/api/jobs/import", json!({ "folderId": folder, "paths": [path], "mode": "move" }));
    let item = s.items(folder.as_str().unwrap(), 1)[0]["id"].clone();
    assert_eq!(fetch(s.addr, &format!("/api/items/{}/thumb", item.as_str().unwrap()), s.cookie, "").0, 200);
    assert_eq!(s.post("/api/tags/assign", json!({ "ids": [item], "tags": [format!("moved-{private}")] })).status, 200);
    let moved = s.post("/api/jobs/move", json!({ "folderIds": [folder], "folderId": "zone-private" })).body["id"].clone();
    for _ in 0..100 {
        if s.post("/api/jobs/move/result", json!({ "id": moved })).status == 200 {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let result = s.post("/api/jobs/move/result", json!({ "id": moved })).body;
    assert_eq!((result["folders"].as_array().unwrap().len(), result["kept"].clone()), (1, json!(0)));

    // Nor does one of Public that gets a password of its own, with its name hidden, or what is put in it later.
    let folder = s.post("/api/folders", json!({ "parentId": "zone-public", "name": format!("moved-{own}") })).body["id"].clone();
    let path = source.join(format!("{own}-moved.png"));
    fs::write(&path, png_with(&own)).unwrap();
    s.post("/api/jobs/import", json!({ "folderId": folder, "paths": [path], "mode": "move" }));
    let item = s.items(folder.as_str().unwrap(), 1)[0]["id"].clone();
    assert_eq!(fetch(s.addr, &format!("/api/items/{}/thumb", item.as_str().unwrap()), s.cookie, "").0, 200);
    let protect = json!({ "id": folder, "password": "throwaway-own", "master": "throwaway-master", "hideName": true });
    let job = s.post("/api/vaults/protect", protect).body["id"].clone();
    let ended = |job: &Value| {
        let find = || s.get("/api/jobs").body.as_array().unwrap().iter().find(|j| j["id"] == *job && j["finished"] == json!(true)).cloned();
        (0..100).find_map(|_| find().or_else(|| (std::thread::sleep(Duration::from_millis(100)), None).1)).expect("the job ends")
    };
    let vault = ended(&job);
    assert_eq!(vault["problem"], Value::Null);
    fill_zone(&s, "public", vault["folderId"].as_str().unwrap(), &own, &source);

    // Nor a single file that gets one, with its name and its tags hidden.
    let path = source.join(format!("{own}-alone.png"));
    fs::write(&path, png_with(&own)).unwrap();
    s.post("/api/jobs/import", json!({ "folderId": "zone-public", "paths": [path], "mode": "move" }));
    let item = s.items("zone-public", 1)[0]["id"].clone();
    assert_eq!(fetch(s.addr, &format!("/api/items/{}/thumb", item.as_str().unwrap()), s.cookie, "").0, 200);
    s.post("/api/tags/assign", json!({ "ids": [item], "tags": [format!("{own}-alone")] }));
    let protect = json!({ "id": item, "password": "throwaway-own", "master": "throwaway-master", "hideName": true, "hideTags": true });
    assert_eq!(ended(&s.post("/api/vaults/protect", protect).body["id"])["problem"], Value::Null);

    // Locked, with the service still running.
    assert_eq!(s.post("/api/lock", json!({})).status, 200);
    let locked = find(&[&private, &hidden, &own], tmp.path(), started);
    assert!(locked.is_empty(), "text from a protected zone is on disk after locking:\n{}", locked.join("\n"));

    for what in ["file", "marks", "eq", "resume", "thumb"] {
        assert_eq!(s.get(&format!("/api/items/{clip}/{what}")).status, 404, "{what} of a locked zone");
    }

    // A locked zone does not list its folders either.
    let tree = s.get("/api/tree").body.to_string();
    assert!(!tree.contains(&private) && !tree.contains(&hidden) && !tree.contains(&own), "a locked zone's folders must not be listed");

    // And with the service stopped.
    drop(runtime);
    let stopped = find(&[&private, &hidden, &own], tmp.path(), started);
    assert!(stopped.is_empty(), "text from a protected zone is on disk after the service stopped:\n{}", stopped.join("\n"));
}
