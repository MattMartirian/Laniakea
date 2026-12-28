//! Leaving the computer locks the protected zones, with the real key guardian.

use laniakea_service::Leaving;
use serde_json::{Value, json};

mod common;
use common::{call, open_with_lock};

#[test]
fn the_zones_lock_when_the_computer_sleeps_or_its_screen_locks_unless_told_not_to() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let (_runtime, addr, cookie, auto_lock) = open_with_lock(home, &home.join("default"));
    let post = |path: &str, body: Value| {
        let reply = call(addr, "POST", path, Some(&cookie), Some(&body));
        assert_eq!(reply.status, 200, "{path}: {:?}", reply.body);
        reply.body
    };
    let settings = || call(addr, "GET", "/api/protected/settings", Some(&cookie), None).body;
    let unlock = || assert_eq!(post("/api/unlock", json!({ "zone": "private", "password": "throwaway" })), json!({ "ok": true }));
    // Making a folder in a zone needs it to be open.
    let is_open = || call(addr, "POST", "/api/folders", Some(&cookie), Some(&json!({ "parentId": "zone-private", "name": fresh_name() }))).status == 200;

    let library = home.join("library");
    post("/api/setup", json!({ "path": library, "masterPassword": "throwaway", "hiddenPassword": "throwaway-hidden", "masterUnlocksSingle": true }));
    assert_eq!(settings(), json!({ "masterUnlocksSingle": true, "lockOnSleep": true, "lockOnScreenLock": true }), "both on from the start");
    auto_lock.on(Leaving::SessionEnd);
    assert!(!auto_lock.on(Leaving::Sleep), "with nothing open there is nothing to lock");

    for leaving in [Leaving::Sleep, Leaving::ScreenLocked, Leaving::SessionEnd] {
        unlock();
        assert!(is_open());
        assert!(auto_lock.on(leaving), "{leaving:?}");
        assert!(!is_open(), "{leaving:?}");
    }

    // Each one can be turned off on its own, and that does not touch the other settings.
    unlock();
    post("/api/protected/settings", json!({ "lockOnSleep": false }));
    assert_eq!(settings(), json!({ "masterUnlocksSingle": true, "lockOnSleep": false, "lockOnScreenLock": true }));
    assert!(!auto_lock.on(Leaving::Sleep) && is_open());
    post("/api/protected/settings", json!({ "lockOnSleep": true, "lockOnScreenLock": false }));
    assert!(!auto_lock.on(Leaving::ScreenLocked) && is_open());
    assert!(!auto_lock.on(Leaving::ScreenUnlocked) && is_open());
    // The end of the session is not a choice.
    post("/api/protected/settings", json!({ "lockOnSleep": false }));
    assert!(auto_lock.on(Leaving::SessionEnd) && !is_open());
}

/// A folder name not used before.
fn fresh_name() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    format!("folder {}", NEXT.fetch_add(1, Ordering::Relaxed))
}
