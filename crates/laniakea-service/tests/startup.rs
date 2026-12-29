//! How long a clean service takes to be ready (GDD section 8: speed). It starts on throwaway folders and must
//! answer its first request quickly. The limits are loose on purpose, since CI machines vary; they catch a
//! start that turns from milliseconds into seconds. Run with `--release --nocapture` to see the real times.

use std::time::{Duration, Instant};

use laniakea_service::{Options, start};

mod common;
use common::call;

#[test]
fn a_clean_service_is_ready_and_answers_at_once() {
    let tmp = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let began = Instant::now();
    let running =
        runtime.block_on(start(Options { config_dir: tmp.path().join("service"), default_library: tmp.path().join("default"), portable: false })).unwrap();
    let started = began.elapsed();

    let token = running.launch_url.split("token=").nth(1).unwrap();
    let cookie = call(running.addr, "GET", &format!("/launch?token={token}"), None, None).cookie.unwrap();
    let asked = Instant::now();
    let status = call(running.addr, "GET", "/api/status", Some(&cookie), None);
    let answered = asked.elapsed();

    println!("service start: {started:?}, first status answer: {answered:?}");
    assert_eq!(status.status, 200);
    assert!(started < Duration::from_secs(3), "the service took {started:?} to start");
    assert!(answered < Duration::from_millis(500), "the first answer took {answered:?}");
}
