//! The real worker binary, driven the way the service will: frames over stdin and stdout.

use std::io::{BufReader, Cursor, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use image::{ImageBuffer, ImageFormat, Rgb};
use laniakea_worker::{Failure, MAX_REPLY_PAYLOAD, MAX_REQUEST_PAYLOAD, Reply, Request, read_frame, write_frame};

struct Worker {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
}

impl Worker {
    fn start() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_laniakea-worker"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Worker { child, stdin, stdout }
    }

    fn ask(&mut self, request: Request, bytes: &[u8]) -> (Reply, Vec<u8>) {
        write_frame(self.stdin.as_mut().unwrap(), &request, bytes, MAX_REQUEST_PAYLOAD).unwrap();
        read_frame(&mut self.stdout, MAX_REPLY_PAYLOAD).unwrap().expect("a reply")
    }
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    ImageBuffer::from_pixel(w, h, Rgb([200u8, 40, 90])).write_to(&mut Cursor::new(&mut out), ImageFormat::Png).unwrap();
    out
}

#[test]
fn probes_and_makes_thumbnails_one_request_after_another() {
    let mut worker = Worker::start();
    let file = png(1200, 600);
    assert_eq!(worker.ask(Request::Probe, &file).0, Reply::Probed { width: 1200, height: 600 });

    let (reply, data) = worker.ask(Request::Thumbnail { max_edge: 300 }, &file);
    assert_eq!(reply, Reply::Thumbnail { width: 300, height: 150, mime: "image/jpeg".into() });
    let thumb = image::load_from_memory(&data).unwrap();
    assert_eq!((thumb.width(), thumb.height()), (300, 150));

    // Still alive and answering.
    assert_eq!(worker.ask(Request::Probe, &png(4, 3)).0, Reply::Probed { width: 4, height: 3 });
}

#[test]
fn bad_files_are_failures_not_crashes() {
    let mut worker = Worker::start();
    assert_eq!(worker.ask(Request::Probe, b"not an image at all").0, Reply::Failed { failure: Failure::Unsupported });
    assert_eq!(worker.ask(Request::Probe, b"").0, Reply::Failed { failure: Failure::Unsupported });
    // Real header, cut short: it decodes as far as it can and then fails.
    let file = png(400, 400);
    let (reply, _) = worker.ask(Request::Thumbnail { max_edge: 100 }, &file[..file.len() / 2]);
    assert_eq!(reply, Reply::Failed { failure: Failure::Corrupt });
    // The same worker still works afterwards.
    assert!(matches!(worker.ask(Request::Probe, &file).0, Reply::Probed { .. }));
}

#[test]
fn a_decompression_bomb_is_refused_by_the_limits() {
    // A valid 1-pixel-tall PNG header claiming 100,000 x 100,000 pixels.
    let mut file = png(8, 8);
    file[16..20].copy_from_slice(&100_000u32.to_be_bytes());
    file[20..24].copy_from_slice(&100_000u32.to_be_bytes());
    let mut worker = Worker::start();
    let (reply, _) = worker.ask(Request::Probe, &file);
    assert!(matches!(reply, Reply::Failed { failure: Failure::TooBig | Failure::Corrupt }), "{reply:?}");
}

#[test]
fn it_exits_cleanly_when_the_service_closes_its_input() {
    let mut worker = Worker::start();
    drop(worker.stdin.take());
    assert!(worker.child.wait().unwrap().success());
}

#[test]
fn it_stops_on_a_hostile_frame_instead_of_guessing() {
    let mut worker = Worker::start();
    // A header length of 4 GiB.
    worker.stdin.as_mut().unwrap().write_all(&u32::MAX.to_le_bytes()).unwrap();
    assert!(!worker.child.wait().unwrap().success());
}
