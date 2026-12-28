//! The pool against the real worker, and against workers that misbehave.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::Duration;

use image::{ImageBuffer, ImageFormat, Rgb};
use laniakea_worker::Failure;
use laniakea_worker::client::{ClientError, WorkerPool};

fn worker() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_laniakea-worker"))
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    ImageBuffer::from_pixel(w, h, Rgb([10u8, 120, 200])).write_to(&mut Cursor::new(&mut out), ImageFormat::Png).unwrap();
    out
}

#[test]
fn the_pool_answers_and_reuses_its_workers() {
    let pool = WorkerPool::new(&worker(), 2, Duration::from_secs(20));
    for _ in 0..5 {
        assert_eq!(pool.probe(png(64, 32)).unwrap(), (64, 32));
    }
    let (mime, data) = pool.thumbnail(png(800, 400), 200).unwrap();
    assert_eq!(mime, "image/jpeg");
    assert_eq!(image::load_from_memory(&data).unwrap().width(), 200);
}

#[test]
fn a_bad_file_is_a_failure_and_the_next_file_still_works() {
    let pool = WorkerPool::new(&worker(), 1, Duration::from_secs(20));
    assert_eq!(pool.probe(b"garbage".to_vec()), Err(ClientError::Failed(Failure::Unsupported)));
    assert_eq!(pool.probe(png(8, 8)).unwrap(), (8, 8));
}

#[test]
fn many_threads_share_the_pool() {
    let pool = std::sync::Arc::new(WorkerPool::new(&worker(), 3, Duration::from_secs(20)));
    let threads: Vec<_> = (1..=12u32)
        .map(|n| {
            let pool = pool.clone();
            std::thread::spawn(move || assert_eq!(pool.probe(png(10 * n, 5)).unwrap(), (10 * n, 5)))
        })
        .collect();
    threads.into_iter().for_each(|t| t.join().unwrap());
}

#[test]
fn a_missing_worker_is_unavailable_not_a_panic() {
    let pool = WorkerPool::new(&PathBuf::from("no-such-worker-program"), 1, Duration::from_secs(2));
    assert_eq!(pool.probe(png(4, 4)), Err(ClientError::Unavailable));
}

/// The pool starts a program with no arguments, so a one-line script passes the mode.
#[cfg(windows)]
fn launcher(program: &Path, mode: &str) -> PathBuf {
    let script = std::env::temp_dir().join(format!("laniakea-fake-{mode}-{}.cmd", std::process::id()));
    std::fs::write(&script, format!("@echo off\r\n\"{}\" {mode}\r\n", program.display())).unwrap();
    script
}

/// The pool starts a program with no arguments, so the name of a link tells the mode. It is not a
/// script because Linux refuses to run a file that is open for writing ("text file busy"), and a
/// process started by another test at that moment holds a copy of the open file.
#[cfg(unix)]
fn launcher(program: &Path, mode: &str) -> PathBuf {
    let link = std::env::temp_dir().join(format!("laniakea-{}-fake-{mode}", std::process::id()));
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(program, &link).unwrap();
    link
}

/// A pool whose "worker" is the misbehaving example program in the given mode.
/// Examples are built by `cargo test` into `target/<profile>/examples`.
fn fake(mode: &str, deadline: Duration) -> WorkerPool {
    let name = if cfg!(windows) { "fake_worker.exe" } else { "fake_worker" };
    // Next to the real worker, which Cargo places in the profile folder; where that is depends on its layout.
    let profile = worker().parent().unwrap().to_owned();
    let program = [profile.join("examples"), profile.parent().unwrap().join("examples")]
        .into_iter()
        .map(|dir| dir.join(name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| profile.join("examples").join(name));
    assert!(program.is_file(), "build the example first: {}", program.display());
    let launcher = launcher(&program, mode);
    // On Windows the launcher is a script that starts the example, which a confined worker may not do.
    WorkerPool::new(&launcher, 1, deadline).unconfined()
}

#[test]
fn a_worker_that_hangs_is_killed_at_the_deadline_and_the_file_is_refused() {
    let pool = fake("hang", Duration::from_millis(800));
    let file = png(4, 4);
    let started = std::time::Instant::now();
    assert_eq!(pool.probe(file.clone()), Err(ClientError::Timeout));
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(pool.probe(file), Err(ClientError::NotProcessable));
}

#[test]
fn a_worker_that_dies_or_babbles_is_a_crash_and_the_file_is_refused() {
    for mode in ["crash", "garbage"] {
        let pool = fake(mode, Duration::from_secs(10));
        let file = png(4, 4);
        assert_eq!(pool.probe(file.clone()), Err(ClientError::Crashed), "{mode}");
        assert_eq!(pool.probe(file), Err(ClientError::NotProcessable), "{mode}");
    }
}

/// Letting go of the confinement ends the worker, so none is left behind.
#[cfg(windows)]
#[test]
fn dropping_the_confinement_kills_the_worker() {
    use std::process::{Command, Stdio};
    let mut child = Command::new(worker()).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
    let held = laniakea_worker::sandbox::confine(&child).unwrap();
    assert!(child.try_wait().unwrap().is_none());
    drop(held);
    for _ in 0..50 {
        if child.try_wait().unwrap().is_some() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    panic!("the worker outlived its confinement");
}
