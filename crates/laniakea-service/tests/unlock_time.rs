//! An unlock that fails takes the same time whatever was wrong, so the wait tells nothing (OD-16, INV-S6). With the real
//! guardian and the real cost of a password. On its own here, so no other test takes the processor meanwhile.

use std::time::{Duration, Instant};

use serde_json::json;

mod common;
use common::{call, open};

#[test]
fn a_wrong_password_and_a_zone_that_does_not_exist_take_the_same() {
    let tmp = tempfile::tempdir().unwrap();
    let (_runtime, addr, cookie) = open(tmp.path(), &tmp.path().join("default"));
    let post = |path: &str, body: serde_json::Value| call(addr, "POST", path, Some(&cookie), Some(&body));
    let attempt = |zone: &str| {
        let started = Instant::now();
        assert_eq!(post("/api/unlock", json!({ "zone": zone, "password": "not it" })).body, json!({ "ok": false }), "{zone}");
        started.elapsed()
    };
    let nowhere = format!("vault:{}", "0".repeat(32));
    // The quickest of a few, because the computer may be busy with something else in one of them.
    let quickest = |zone: &str| (0..4).map(|_| attempt(zone)).min().unwrap();

    let without_library = quickest("private");
    let body = json!({ "path": tmp.path().join("library"), "masterPassword": "throwaway", "hiddenPassword": "hidden", "masterUnlocksSingle": true });
    assert_eq!(post("/api/setup", body).status, 200);
    let times = [without_library, quickest("private"), quickest("hidden"), quickest(&nowhere)];
    let (least, most) = (times.iter().min().unwrap(), times.iter().max().unwrap());
    assert!(*most - *least < Duration::from_millis(60), "{times:?}");
}
