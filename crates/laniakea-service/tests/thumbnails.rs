//! The thumbnails of small, heavy PNGs through the real service and worker: every request must be answered with
//! a picture, however many arrive at once, and after the file was edited outside the app and the library scanned.
//! Needs `LANIAKEA_WORKER` (see the canary test); skips without it outside CI.

use std::fs;
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

mod common;
use common::{call, fetch, open, png_noise};

fn is_picture(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x89, b'P', b'N', b'G']) || bytes.starts_with(&[0xFF, 0xD8]) || bytes.starts_with(b"RIFF")
}

#[test]
fn small_heavy_pngs_always_get_their_thumbnail() {
    if !std::env::var_os("LANIAKEA_WORKER").is_some_and(|p| Path::new(&p).is_file()) {
        assert!(std::env::var_os("CI").is_none(), "CI must build the worker and set LANIAKEA_WORKER");
        eprintln!("LANIAKEA_WORKER is not set: skipping the thumbnail test");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let (config, library, source) = (tmp.path().join("service"), tmp.path().join("files"), tmp.path().join("source"));
    fs::create_dir(&source).unwrap();
    let (runtime, addr, cookie) = open(&config, &tmp.path().join("default"));
    let post = |path: &str, body: Value| call(addr, "POST", path, Some(&cookie), Some(&body));
    let made = post(
        "/api/setup",
        json!({ "path": library.to_string_lossy(), "masterPassword": "throwaway-master", "hiddenPassword": "throwaway-hidden", "masterUnlocksSingle": true }),
    );
    assert_eq!(made.status, 200, "{:?}", made.body);

    // The sizes of the two pictures that went missing: about 150 KB and 120 KB, both under the thumbnail edge.
    let files = [("huevooo.png", png_noise(236, 435, 1)), ("Captura de pantalla.png", png_noise(277, 321, 2)), ("other.png", png_noise(300, 200, 3))];
    let mut paths = Vec::new();
    for (name, bytes) in &files {
        let path = source.join(name);
        fs::write(&path, bytes).unwrap();
        paths.push(path.to_string_lossy().into_owned());
    }
    assert_eq!(post("/api/jobs/import", json!({ "folderId": "zone-public", "paths": paths, "mode": "copy" })).status, 200);
    let query =
        json!({ "query": { "folderId": "zone-public", "text": "", "tags": [], "anyTags": [], "sort": "name", "deep": false }, "offset": 0, "limit": 20 });
    let mut items = Vec::new();
    for _ in 0..100 {
        items = post("/api/items/list", query.clone()).body["items"].as_array().cloned().unwrap_or_default();
        if items.len() == files.len() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(items.len(), files.len(), "the import finished");
    let ids: Vec<String> = items.iter().map(|i| i["id"].as_str().unwrap().to_owned()).collect();

    // They are made without anyone asking for them.
    let made = || {
        let mut found = Vec::new();
        let thumbs = library.join("index").join("thumbs");
        if thumbs.is_dir() {
            common::files_under(&thumbs, &mut found);
        }
        found.iter().filter(|path| path.extension().is_none()).count()
    };
    let started = std::time::Instant::now();
    while made() < files.len() {
        assert!(started.elapsed() < Duration::from_secs(20), "{} of {} thumbnails made ahead", made(), files.len());
        std::thread::sleep(Duration::from_millis(100));
    }
    fs::remove_dir_all(library.join("index").join("thumbs")).unwrap();

    let thumb_ok = |id: &str, extra: &str| {
        let (status, headers, body) = fetch(addr, &format!("/api/items/{id}/thumb"), &cookie, extra);
        assert!(status == 200 || status == 206, "thumbnail of {id}: status {status}\n{headers}");
        assert!(is_picture(&body) || status == 206, "thumbnail of {id}: not a picture ({} bytes)\n{headers}", body.len());
    };

    // Many at once, the way a grid filling up and being toggled asks for them, and asked again afterwards.
    std::thread::scope(|scope| {
        for round in 0..4 {
            for id in &ids {
                for _ in 0..3 {
                    scope.spawn(|| thumb_ok(id, ""));
                }
            }
            let _ = round;
        }
    });
    for id in &ids {
        thumb_ok(id, "");
        thumb_ok(id, "Range: bytes=0-\r\n");
    }

    // The files are edited outside the app (a new size and time), the library is scanned, and they are asked again,
    // while a request for each is already in flight.
    for (name, _) in &files {
        let path = library.join("Public").join(name);
        fs::write(&path, png_noise(240, 440, 9)).unwrap();
    }
    std::thread::scope(|scope| {
        for id in &ids {
            scope.spawn(|| thumb_ok(id, ""));
        }
        scope.spawn(|| assert_eq!(post("/api/scan", json!({})).status, 200));
    });
    for id in &ids {
        thumb_ok(id, "");
    }
    drop(runtime);
}

/// Not a check: starts the service on a throwaway library full of heavy PNGs and keeps it up, so the real window can
/// be driven against it by hand (`cargo test -p laniakea-service --test thumbnails serve -- --ignored --nocapture`).
#[test]
#[ignore]
fn serve_a_library_of_heavy_pngs_for_a_manual_check() {
    let tmp = tempfile::tempdir().unwrap();
    let (config, library, source) = (tmp.path().join("service"), tmp.path().join("files"), tmp.path().join("source"));
    fs::create_dir(&source).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let running = runtime
        .block_on(laniakea_service::start(laniakea_service::Options {
            config_dir: config.clone(),
            default_library: tmp.path().join("default"),
            portable: false,
        }))
        .unwrap();
    let token = running.launch_url.split("token=").nth(1).unwrap().to_owned();
    let cookie = call(running.addr, "GET", &format!("/launch?token={token}"), None, None).cookie.unwrap();
    let post = |path: &str, body: Value| call(running.addr, "POST", path, Some(&cookie), Some(&body));
    post(
        "/api/setup",
        json!({ "path": library.to_string_lossy(), "masterPassword": "throwaway-master", "hiddenPassword": "throwaway-hidden", "masterUnlocksSingle": true }),
    );
    let mut paths = Vec::new();
    for n in 0..40u32 {
        let (w, h) = if n == 3 {
            (236, 435)
        } else if n == 7 {
            (277, 321)
        } else {
            (200 + n * 7, 150 + n * 11)
        };
        let path = source.join(format!("pic-{n:02}.png"));
        fs::write(&path, png_noise(w, h, n)).unwrap();
        paths.push(path.to_string_lossy().into_owned());
    }
    post("/api/jobs/import", json!({ "folderId": "zone-public", "paths": paths, "mode": "copy" }));
    println!("COOKIE {cookie} ADDR {}", running.addr);
    std::thread::sleep(Duration::from_secs(std::env::var("SERVE_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(900)));
}
