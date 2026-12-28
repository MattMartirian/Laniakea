//! A stand-in worker that misbehaves on purpose, for the client's tests:
//! `fake_worker hang | crash | garbage`, or started through a link named `fake-<mode>`.

use std::io::{Read, Write};
use std::time::Duration;

fn main() {
    let mut args = std::env::args();
    let started_as = args.next().unwrap_or_default();
    let mode = args.next().or_else(|| started_as.rsplit_once("fake-").map(|(_, mode)| mode.to_owned()));
    match mode.as_deref() {
        // Reads its input and never answers.
        Some("hang") => {
            let mut head = [0u8; 4];
            let _ = std::io::stdin().read_exact(&mut head);
            std::thread::sleep(Duration::from_secs(60));
        }
        // Answers with bytes that are not a frame.
        Some("garbage") => {
            let mut head = [0u8; 4];
            let _ = std::io::stdin().read_exact(&mut head);
            let _ = std::io::stdout().write_all(b"this is not a frame at all, not even close");
            let _ = std::io::stdout().flush();
            std::thread::sleep(Duration::from_secs(5));
        }
        // Leaves at once.
        _ => std::process::exit(3),
    }
}
