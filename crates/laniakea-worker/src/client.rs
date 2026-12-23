//! The service's side of the worker: a small pool of worker processes, each
//! asked one thing at a time, with a deadline on every request.
//!
//! A worker that times out, crashes or sends something malformed is killed and
//! replaced on the next request. A file that did that is remembered (by its
//! hash) and refused from then on, so one bad file cannot make the pool
//! restart in a loop.

use std::collections::HashSet;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use crate::{Failure, MAX_REPLY_PAYLOAD, MAX_REQUEST_PAYLOAD, Reply, Request, read_frame, write_frame};

/// Longest a worker may take for one file.
pub const DEFAULT_DEADLINE: Duration = Duration::from_secs(30);

/// Why a request did not come back with an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ClientError {
    /// The worker program cannot be started (missing, or not allowed to run).
    #[error("worker_unavailable")]
    Unavailable,
    /// It did not answer in time and was killed.
    #[error("worker_timeout")]
    Timeout,
    /// It died or sent something malformed.
    #[error("worker_crashed")]
    Crashed,
    /// This file already made a worker fail; it is not tried again.
    #[error("not_processable")]
    NotProcessable,
    /// The worker answered, but could not decode the file.
    #[error("decode_failed")]
    Failed(Failure),
}

struct Running {
    child: Child,
    _confinement: Option<crate::sandbox::Confinement>,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

pub struct WorkerPool {
    program: PathBuf,
    deadline: Duration,
    confined: bool,
    slots: Vec<Mutex<Option<Running>>>,
    next: AtomicUsize,
    poisoned: Mutex<HashSet<[u8; 32]>>,
}

/// Where the worker program lives: `LANIAKEA_WORKER`, else next to this executable.
pub fn find_worker() -> PathBuf {
    if let Some(path) = std::env::var_os("LANIAKEA_WORKER") {
        return PathBuf::from(path);
    }
    let name = if cfg!(windows) { "laniakea-worker.exe" } else { "laniakea-worker" };
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(name)))
        .unwrap_or_else(|| PathBuf::from(name))
}

impl WorkerPool {
    /// A pool of `size` workers (started when first needed) running `program`.
    pub fn new(program: &Path, size: usize, deadline: Duration) -> Self {
        Self {
            program: program.to_owned(),
            deadline,
            confined: true,
            slots: (0..size.max(1)).map(|_| Mutex::new(None)).collect(),
            next: AtomicUsize::new(0),
            poisoned: Mutex::new(HashSet::new()),
        }
    }

    /// Starts the workers without the operating system's limits. For tests whose stand-in
    /// worker starts other programs; the app never does this.
    pub fn unconfined(mut self) -> Self {
        self.confined = false;
        self
    }

    /// A pool with the usual size and deadline, running the worker found by [`find_worker`].
    pub fn discover() -> Self {
        let size = thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 4));
        Self::new(&find_worker(), size, DEFAULT_DEADLINE)
    }

    /// Width and height as the image is meant to be seen.
    pub fn probe(&self, bytes: Vec<u8>) -> Result<(u32, u32), ClientError> {
        match self.call(Request::Probe, bytes)? {
            (Reply::Probed { width, height }, _) => Ok((width, height)),
            (Reply::Failed { failure }, _) => Err(ClientError::Failed(failure)),
            _ => Err(ClientError::Crashed),
        }
    }

    /// A thumbnail that fits `max_edge`: its content type and bytes.
    pub fn thumbnail(&self, bytes: Vec<u8>, max_edge: u32) -> Result<(String, Vec<u8>), ClientError> {
        match self.call(Request::Thumbnail { max_edge }, bytes)? {
            (Reply::Thumbnail { mime, .. }, data) => Ok((mime, data)),
            (Reply::Failed { failure }, _) => Err(ClientError::Failed(failure)),
            _ => Err(ClientError::Crashed),
        }
    }

    /// The camera and shooting data of a photo; empty when it has none.
    pub fn exif(&self, bytes: Vec<u8>) -> Result<Vec<crate::ExifEntry>, ClientError> {
        match self.call(Request::Exif, bytes)? {
            (Reply::Exif, data) => serde_json::from_slice(&data).map_err(|_| ClientError::Crashed),
            (Reply::Failed { failure }, _) => Err(ClientError::Failed(failure)),
            _ => Err(ClientError::Crashed),
        }
    }

    /// What a song says about itself and how it looks: tags, properties, waveform and spectrogram.
    pub fn audio_info(&self, bytes: Vec<u8>) -> Result<crate::AudioInfo, ClientError> {
        match self.call(Request::AudioInfo, bytes)? {
            (Reply::AudioInfo, data) => serde_json::from_slice(&data).map_err(|_| ClientError::Crashed),
            (Reply::Failed { failure }, _) => Err(ClientError::Failed(failure)),
            _ => Err(ClientError::Crashed),
        }
    }

    /// The picture embedded in a song, as a thumbnail: its content type and bytes. `unsupported` when it has none.
    pub fn audio_cover(&self, bytes: Vec<u8>, max_edge: u32) -> Result<(String, Vec<u8>), ClientError> {
        match self.call(Request::AudioCover { max_edge }, bytes)? {
            (Reply::Thumbnail { mime, .. }, data) => Ok((mime, data)),
            (Reply::Failed { failure }, _) => Err(ClientError::Failed(failure)),
            _ => Err(ClientError::Crashed),
        }
    }

    fn spawn(&self) -> Result<Running, ClientError> {
        let mut child = Command::new(&self.program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| ClientError::Unavailable)?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            return Err(ClientError::Unavailable);
        };
        // A worker that cannot be confined is not used at all.
        let confinement = if self.confined {
            match crate::sandbox::confine(&child) {
                Ok(held) => Some(held),
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(ClientError::Unavailable);
                }
            }
        } else {
            None
        };
        Ok(Running { child, _confinement: confinement, stdin, stdout: BufReader::new(stdout) })
    }

    /// A free worker if there is one, else wait for the next in turn.
    fn acquire(&self) -> MutexGuard<'_, Option<Running>> {
        for slot in &self.slots {
            if let Ok(guard) = slot.try_lock() {
                return guard;
            }
        }
        let at = self.next.fetch_add(1, Ordering::Relaxed) % self.slots.len();
        self.slots[at].lock().unwrap_or_else(|p| p.into_inner())
    }

    fn call(&self, request: Request, bytes: Vec<u8>) -> Result<(Reply, Vec<u8>), ClientError> {
        if bytes.len() as u64 > MAX_REQUEST_PAYLOAD {
            return Err(ClientError::Failed(Failure::TooBig));
        }
        let key = *blake3::hash(&bytes).as_bytes();
        if self.poisoned.lock().unwrap_or_else(|p| p.into_inner()).contains(&key) {
            return Err(ClientError::NotProcessable);
        }
        let bytes = Arc::new(bytes);
        let mut slot = self.acquire();
        loop {
            let (running, fresh) = match slot.take() {
                Some(running) => (running, false),
                None => (self.spawn()?, true),
            };
            let Running { mut child, _confinement, mut stdin, mut stdout } = running;

            // The worker's pipes move to a helper thread, so a worker that stops reading or
            // answering cannot block this one past the deadline.
            let (tx, rx) = mpsc::channel();
            let sent = Arc::clone(&bytes);
            thread::spawn(move || {
                let outcome = write_frame(&mut stdin, &request, &sent, MAX_REQUEST_PAYLOAD)
                    .and_then(|()| read_frame::<_, Reply>(&mut stdout, MAX_REPLY_PAYLOAD));
                let _ = tx.send((stdin, stdout, outcome));
            });

            match rx.recv_timeout(self.deadline) {
                Ok((stdin, stdout, Ok(Some(answer)))) => {
                    *slot = Some(Running { child, _confinement, stdin, stdout });
                    return Ok(answer);
                }
                Ok(_) => {
                    kill(&mut child);
                    // A worker kept from an earlier request may simply have died in between: try once with a new one.
                    if fresh {
                        self.poison(key);
                        return Err(ClientError::Crashed);
                    }
                }
                Err(_) => {
                    kill(&mut child);
                    self.poison(key);
                    return Err(ClientError::Timeout);
                }
            }
        }
    }

    fn poison(&self, key: [u8; 32]) {
        self.poisoned.lock().unwrap_or_else(|p| p.into_inner()).insert(key);
    }
}

fn kill(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

impl Drop for WorkerPool {
    fn drop(&mut self) {
        for slot in &self.slots {
            if let Some(Running { mut child, stdin, .. }) = slot.lock().unwrap_or_else(|p| p.into_inner()).take() {
                // Closing its input is the polite way to stop it; kill if it lingers.
                drop(stdin);
                kill(&mut child);
            }
        }
    }
}
