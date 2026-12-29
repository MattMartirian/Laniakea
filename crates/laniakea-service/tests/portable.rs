//! The portable program, end to end over HTTP: everything goes in `mydata`, beside it, and is found again when that
//! folder is somewhere else. Everything lives in temporary folders with throwaway passwords.

use std::fs;
use std::path::Path;

use laniakea_service::{Options, PORTABLE_DIR, start};
use serde_json::{Value, json};

mod common;
use common::{Reply, call};

/// Runs the program that is in `beside`, for as long as `with` needs it.
fn run(beside: &Path, with: impl FnOnce(&dyn Fn(&str, &str, Option<Value>) -> Reply)) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let running = runtime.block_on(start(Options::portable(beside).unwrap())).unwrap();
    let token = running.launch_url.split("token=").nth(1).unwrap();
    let cookie = call(running.addr, "GET", &format!("/launch?token={token}"), None, None).cookie.unwrap();
    with(&|method, path, body| call(running.addr, method, path, Some(&cookie), body.as_ref()));
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

#[test]
fn everything_is_beside_the_program_and_moves_with_it() {
    let tmp = tempfile::tempdir().unwrap();
    let first = tmp.path().join("first");
    let other = tmp.path().join("other");
    fs::create_dir(&first).unwrap();
    let mydata = first.join(PORTABLE_DIR);

    run(&first, |ask| {
        // The folders are there from the start, and the wizard is still to come.
        let status = ask("GET", "/api/status", None).body;
        assert_eq!((&status["portable"], &status["setUp"], &status["library"], &status["lost"]), (&json!(true), &json!(false), &Value::Null, &Value::Null));
        assert_eq!(status["defaultLibrary"], json!(mydata));
        assert!(mydata.join("Public").is_dir() && mydata.join("index").is_dir() && mydata.join("laniakea.json").is_file());
        assert_eq!(ask("POST", "/api/setup/check", Some(json!({ "path": mydata }))).body["empty"], json!(true));

        // Nowhere else, whoever asks.
        let elsewhere = json!({ "path": other, "masterPassword": "throwaway master", "masterUnlocksSingle": true });
        let refused = ask("POST", "/api/setup", Some(elsewhere));
        assert_eq!((refused.status, &refused.body["error"]), (409, &json!("portable_library")));
        assert!(!other.exists());

        let made = ask("POST", "/api/setup", Some(json!({ "path": mydata, "masterPassword": "throwaway master", "masterUnlocksSingle": true })));
        assert_eq!(made.status, 200, "{:?}", made.body);
    });
    assert_eq!(names_in(&first), [PORTABLE_DIR], "nothing but that folder is made beside the program");
    assert!(mydata.join("app/service/config.json").is_file() && mydata.join("master.hdr").is_file() && mydata.join("zones.json").is_file());

    // On another computer, or with another drive letter, the path written down is wrong and does not matter.
    let copy = |from: &Path, to: &Path| {
        fs::create_dir_all(to).unwrap();
        let mut left = vec![(from.to_owned(), to.to_owned())];
        while let Some((from, to)) = left.pop() {
            fs::create_dir_all(&to).unwrap();
            for entry in fs::read_dir(from).unwrap().flatten() {
                let to = to.join(entry.file_name());
                if entry.path().is_dir() {
                    left.push((entry.path(), to));
                } else {
                    fs::copy(entry.path(), to).unwrap();
                }
            }
        }
    };
    copy(&first, &other);
    run(&other, |ask| {
        let status = ask("GET", "/api/status", None).body;
        assert_eq!((&status["setUp"], &status["library"]), (&json!(true), &json!(other.join(PORTABLE_DIR))));
        let unlocked = ask("POST", "/api/unlock", Some(json!({ "zone": "private", "password": "throwaway master" })));
        assert_eq!(unlocked.body["ok"], json!(true));
        // Not even another good library.
        let switched = ask("POST", "/api/library", Some(json!({ "path": mydata })));
        assert_eq!((switched.status, &switched.body["error"]), (409, &json!("portable_library")));
    });
}

#[test]
fn a_library_that_does_not_open_is_not_taken_for_a_first_run() {
    let tmp = tempfile::tempdir().unwrap();
    let mydata = tmp.path().join(PORTABLE_DIR);
    run(tmp.path(), |ask| {
        let made = ask("POST", "/api/setup", Some(json!({ "path": mydata, "masterPassword": "throwaway master", "masterUnlocksSingle": true })));
        assert_eq!(made.status, 200, "{:?}", made.body);
    });
    // As a newer version would leave it.
    fs::write(mydata.join("laniakea.json"), r#"{"format":99}"#).unwrap();
    run(tmp.path(), |ask| {
        let status = ask("GET", "/api/status", None).body;
        assert_eq!((&status["library"], &status["lost"]), (&Value::Null, &json!(mydata)));
        assert_eq!(ask("POST", "/api/library", Some(json!({ "path": mydata }))).body["error"], json!("format_too_new"));
        let over = ask("POST", "/api/setup", Some(json!({ "path": mydata, "masterPassword": "other", "masterUnlocksSingle": true })));
        assert_eq!((over.status, &over.body["error"]), (409, &json!("folder_not_empty")));
    });
}

#[test]
fn a_folder_that_cannot_be_used_is_an_error_and_not_another_place() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join(PORTABLE_DIR), "a file with that name").unwrap();
    assert!(Options::portable(tmp.path()).is_err());
}

#[test]
fn the_installed_program_keeps_its_places() {
    let options = Options::for_current_user();
    assert!(!options.portable && options.window_profile().is_none());
    assert!(!options.default_library.ends_with(PORTABLE_DIR));
}
