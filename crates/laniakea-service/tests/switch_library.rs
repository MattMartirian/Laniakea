//! Changing library over HTTP: the protected zones of the one being left close, and the zones of the next one
//! start locked, whatever was open before.

use std::path::Path;

use serde_json::{Value, json};

mod common;
use common::{call, open};

#[test]
fn a_change_of_library_leaves_every_zone_locked_in_both() {
    let tmp = tempfile::tempdir().unwrap();
    // Two services with their own settings make the two libraries; the first one then moves to the second's.
    let setup = |name: &str, library: &Path| {
        let (runtime, addr, cookie) = open(&tmp.path().join(name), &tmp.path().join("default"));
        let body = json!({ "path": library.to_string_lossy(), "masterPassword": format!("throwaway-{name}"), "hiddenPassword": "throwaway-hidden", "masterUnlocksSingle": true });
        let made = call(addr, "POST", "/api/setup", Some(&cookie), Some(&body));
        assert_eq!(made.status, 200, "{:?}", made.body);
        (runtime, addr, cookie)
    };
    let (first, second) = (tmp.path().join("one"), tmp.path().join("two"));
    drop(setup("second", &second));
    let (_runtime, addr, cookie) = setup("first", &first);
    let post = |path: &str, body: Value| call(addr, "POST", path, Some(&cookie), Some(&body));
    let make_private_folder = || post("/api/folders", json!({ "parentId": "zone-private", "name": "probe" })).status;

    assert_eq!(post("/api/unlock", json!({ "zone": "private", "password": "throwaway-first" })).body["ok"], json!(true));
    assert_eq!(make_private_folder(), 200);

    // A folder that is no library changes nothing: Private stays open.
    assert_eq!(post("/api/library", json!({ "path": tmp.path().join("nothing").to_string_lossy() })).status, 409);
    assert_ne!(make_private_folder(), 404);

    let moved = post("/api/library", json!({ "path": second.to_string_lossy() }));
    assert_eq!(moved.status, 200, "{:?}", moved.body);
    assert_eq!(make_private_folder(), 404, "the next library starts locked");
    assert_eq!(post("/api/unlock", json!({ "zone": "private", "password": "throwaway-first" })).body["ok"], json!(false));
    assert_eq!(post("/api/unlock", json!({ "zone": "private", "password": "throwaway-second" })).body["ok"], json!(true));
    assert_eq!(make_private_folder(), 200);

    assert_eq!(post("/api/library", json!({ "path": first.to_string_lossy() })).status, 200);
    assert_eq!(make_private_folder(), 404, "coming back finds it locked too");
}

#[test]
fn a_library_that_moved_is_found_again_and_nothing_is_made_where_it_was() {
    let tmp = tempfile::tempdir().unwrap();
    let start = || open(&tmp.path().join("service"), &tmp.path().join("default"));
    let (before, after) = (tmp.path().join("before"), tmp.path().join("after").join("Laniakea"));
    let (runtime, addr, cookie) = start();
    let body = json!({ "path": before, "masterPassword": "throwaway", "masterUnlocksSingle": true });
    assert_eq!(call(addr, "POST", "/api/setup", Some(&cookie), Some(&body)).status, 200);
    assert_eq!(call(addr, "GET", "/api/status", Some(&cookie), None).body["lost"], Value::Null);
    drop(runtime);
    std::fs::create_dir(after.parent().unwrap()).unwrap();
    // The files of the service that ended may take a moment to close.
    for _ in 0..100 {
        if std::fs::rename(&before, &after).is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    let (runtime, addr, cookie) = start();
    let status = || call(addr, "GET", "/api/status", Some(&cookie), None).body;
    let choose = |path: &Path| call(addr, "POST", "/api/library", Some(&cookie), Some(&json!({ "path": path })));
    assert_eq!((&status()["library"], &status()["lost"], &status()["setUp"]), (&Value::Null, &json!(before), &json!(false)));
    assert!(!before.exists());
    assert_eq!(choose(&before).status, 409, "still not there");
    assert!(!before.exists());

    assert_eq!(choose(after.parent().unwrap()).status, 200);
    assert_eq!((&status()["library"], &status()["lost"], &status()["setUp"]), (&json!(after), &Value::Null, &json!(true)));
    let opened = call(addr, "POST", "/api/unlock", Some(&cookie), Some(&json!({ "zone": "private", "password": "throwaway" })));
    assert_eq!(opened.body["ok"], json!(true));
    drop(runtime);

    let (_runtime, addr, cookie) = start();
    assert_eq!(call(addr, "GET", "/api/status", Some(&cookie), None).body["library"], json!(after), "it is remembered");
}
