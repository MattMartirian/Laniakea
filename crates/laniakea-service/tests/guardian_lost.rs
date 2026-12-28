//! The key guardian ends while a zone is open, with the whole service around it. It is on its own here because it looks
//! for the guardian among the children of this process.

use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Value, json};

mod common;
use common::{call, open_with_lock};

/// Ends the guardian from outside, the way a crash would. `false` when there is none.
fn end_guardian() -> bool {
    let me = std::process::id();
    let mut command = if cfg!(windows) {
        let find = format!("Get-CimInstance Win32_Process -Filter \"ParentProcessId={me} AND Name='laniakea-guardian.exe'\"");
        let end = format!("$found = @({find}); $found | ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force }}; exit [int]($found.Count -eq 0)");
        let mut powershell = Command::new("powershell");
        powershell.args(["-NoProfile", "-Command", &end]);
        powershell
    } else {
        let mut pkill = Command::new("pkill");
        pkill.args(["-KILL", "-P", &me.to_string(), "laniakea-guard"]);
        pkill
    };
    command.status().unwrap().success()
}

#[test]
fn a_guardian_that_ends_locks_the_open_zones_and_the_next_unlock_starts_another() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let (_runtime, addr, cookie, auto_lock) = open_with_lock(home, &home.join("default"));
    let (told, locked) = mpsc::channel();
    auto_lock.when_idle(move || told.send(()).unwrap());
    let ask = |method: &str, path: &str, body: Value| call(addr, method, path, Some(&cookie), Some(&body));
    let post = |path: &str, body: Value| {
        let reply = ask("POST", path, body);
        assert_eq!(reply.status, 200, "{path}: {:?}", reply.body);
        reply.body
    };
    let unlock = || assert_eq!(post("/api/unlock", json!({ "zone": "private", "password": "throwaway" })), json!({ "ok": true }));
    let files = || {
        let query = json!({ "folderId": "zone-private", "text": "", "sort": "name", "deep": true });
        ask("POST", "/api/items/list", json!({ "query": query, "offset": 0, "limit": 20 }))
    };
    let import = |name: &str| {
        let file = home.join(name);
        std::fs::write(&file, "kept").unwrap();
        post("/api/jobs/import", json!({ "folderId": "zone-private", "paths": [file], "mode": "copy" }));
        loop {
            let jobs = ask("GET", "/api/jobs", Value::Null).body;
            if jobs.as_array().unwrap().iter().all(|job| job["finished"] == json!(true)) {
                assert_eq!(jobs.as_array().unwrap().last().unwrap()["problem"], Value::Null);
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    };

    post("/api/setup", json!({ "path": home.join("library"), "masterPassword": "throwaway", "masterUnlocksSingle": true }));
    unlock();
    import("one.txt");
    assert_eq!(files().body["items"][0]["name"], json!("one.txt"));

    assert!(end_guardian());
    locked.recv_timeout(Duration::from_secs(10)).expect("the window is told");
    assert_eq!(files().status, 404, "the names are not to be read either");

    unlock();
    import("two.txt");
    assert_eq!(files().body["items"].as_array().unwrap().len(), 2, "nothing was lost");
    assert!(locked.recv_timeout(Duration::from_secs(3)).is_err(), "the new one stays");
}
