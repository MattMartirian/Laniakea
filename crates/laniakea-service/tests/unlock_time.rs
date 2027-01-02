//! An unlock that fails takes the same time whatever was wrong, so the wait tells nothing (OD-16, INV-S6). With the real
//! guardian and the real cost of a password. On its own here, so no other test takes the processor meanwhile.

use std::time::{Duration, Instant};

use serde_json::json;

mod common;
use common::{call, open};

#[test]
fn a_wrong_password_and_a_zone_that_does_not_exist_take_the_same() {
    let tmp = tempfile::tempdir().unwrap();
    let service = |name: &str| open(&tmp.path().join(name), &tmp.path().join("default"));
    let (with_library, without) = (service("with"), service("without"));
    let body = json!({ "path": tmp.path().join("library"), "masterPassword": "throwaway", "hiddenPassword": "hidden", "masterUnlocksSingle": true });
    assert_eq!(call(with_library.1, "POST", "/api/setup", Some(&with_library.2), Some(&body)).status, 200);

    let nowhere = format!("vault:{}", "0".repeat(32));
    let cases = [(&without, "private"), (&with_library, "private"), (&with_library, "hidden"), (&with_library, nowhere.as_str())];
    // The quickest of a few, because the computer may be busy with something else in one of them. In turns, so a while in
    // which it is does not fall on one case only.
    let mut times = [Duration::MAX; 4];
    for _ in 0..6 {
        for (((_, addr, cookie), zone), quickest) in cases.iter().zip(&mut times) {
            let started = Instant::now();
            let reply = call(*addr, "POST", "/api/unlock", Some(cookie), Some(&json!({ "zone": zone, "password": "not it" })));
            assert_eq!(reply.body, json!({ "ok": false }), "{zone}");
            *quickest = started.elapsed().min(*quickest);
        }
    }
    let (least, most) = (times.iter().min().unwrap(), times.iter().max().unwrap());
    assert!(*most - *least < Duration::from_millis(60), "{times:?}");
}
