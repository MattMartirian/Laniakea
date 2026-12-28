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
