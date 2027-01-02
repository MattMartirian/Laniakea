//! The service's side: one guardian process, started when first needed.
//!
//! A guardian that times out, dies or sends something malformed is killed. That
//! locks every zone, because its keys die with it: the service must unlock again.
//! That is deliberate, a broken guardian is never trusted with a second try.

use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use laniakea_crypto::backup::{BackupHeader, HEADER_LEN};
use laniakea_crypto::container::SealedPart;
use laniakea_crypto::keys::SecretKey;
use laniakea_worker::sandbox::{Confinement, confine};
use zeroize::Zeroizing;

use crate::{Failure, Kdf, MAX_PAYLOAD, Reply, Request, Stream, read_frame, to_hex, write_frame};

/// Longest a request may take. Unlocking runs Argon2id, which takes seconds by design.
pub const DEFAULT_DEADLINE: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ClientError {
    /// The guardian program cannot be started or confined.
    #[error("guardian_unavailable")]
    Unavailable,
    /// It did not answer in time; it was killed and every zone is locked.
    #[error("guardian_timeout")]
    Timeout,
    /// It died or sent something malformed; every zone is locked.
    #[error("guardian_crashed")]
    Crashed,
    /// It answered no.
    #[error("{0}")]
    Refused(Failure),
}

struct Running {
    child: Child,
    _confinement: Confinement,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

pub struct GuardianClient {
    program: PathBuf,
    deadline: Duration,
    running: Mutex<Option<Running>>,
    /// One ended when it should not have, and with it the keys it had.
    lost: AtomicBool,
}

/// Where the guardian program lives: `LANIAKEA_GUARDIAN`, else next to this executable (or, in a debug build, in a
/// folder a few levels above it, where `cargo` leaves the programs a test executable needs).
pub fn find_guardian() -> PathBuf {
    if let Some(path) = std::env::var_os("LANIAKEA_GUARDIAN") {
        return PathBuf::from(path);
    }
    let name = if cfg!(windows) { "laniakea-guardian.exe" } else { "laniakea-guardian" };
    let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)) else {
        return PathBuf::from(name);
    };
    let beside = dir.join(name);
    // Debug builds only: a test executable sits a few folders below the built programs (`target/debug/...`).
    // A release build looks beside itself and nowhere else.
    if cfg!(debug_assertions)
        && !beside.is_file()
        && let Some(found) = dir.ancestors().skip(1).take(5).map(|up| up.join(name)).find(|p| p.is_file())
    {
        return found;
    }
    beside
}

fn secret_key(bytes: &[u8]) -> Result<SecretKey, ClientError> {
    bytes.try_into().map(SecretKey::from_bytes).map_err(|_| ClientError::Crashed)
}

fn kill(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

impl GuardianClient {
    pub fn new(program: &Path, deadline: Duration) -> Self {
        Self { program: program.to_owned(), deadline, running: Mutex::new(None), lost: AtomicBool::new(false) }
    }

    pub fn discover() -> Self {
        Self::new(&find_guardian(), DEFAULT_DEADLINE)
    }

    /// Unlocks a zone with its password; returns the zone's id, in hex.
    pub fn unlock(&self, zone_header: &[u8], password: &[u8]) -> Result<String, ClientError> {
        match self.call(Request::Unlock { header: to_hex(zone_header) }, password)? {
            (Reply::Unlocked { zone }, _) => Ok(zone),
            _ => Err(ClientError::Crashed),
        }
    }

    /// Takes as long as checking `password` against a slot of this cost. Opens nothing.
    pub fn spend(&self, password: &[u8], kdf: Kdf) -> Result<(), ClientError> {
        self.call(Request::Spend { kdf }, password).map(drop)
    }

    /// Makes the master key under a new master password and returns the encoded master header to store.
    /// The master stays unlocked in the guardian.
    pub fn create_master(&self, password: &[u8], kdf: Kdf) -> Result<Vec<u8>, ClientError> {
        self.call(Request::CreateMaster { kdf }, password).map(|(_, bytes)| bytes)
    }

    /// Opens the master key with the master password; returns the master header's id, in hex.
    pub fn unlock_master(&self, master_header: &[u8], password: &[u8]) -> Result<String, ClientError> {
        match self.call(Request::UnlockMaster { header: to_hex(master_header) }, password)? {
            (Reply::MasterUnlocked { master }, _) => Ok(master),
            _ => Err(ClientError::Crashed),
        }
    }

    /// Makes a zone that the master key opens, with its own password only when one is given. Needs the
    /// master unlocked. Returns the zone's id (hex) and its encoded header to store; the zone stays unlocked.
    pub fn create_zone(&self, own_password: Option<(&[u8], Kdf)>) -> Result<(String, Vec<u8>), ClientError> {
        let (kdf, password) = match own_password {
            Some((password, kdf)) => (Some(kdf), password),
            None => (None, &[][..]),
        };
        match self.call(Request::CreateZone { own_password: kdf }, password)? {
            (Reply::Unlocked { zone }, header) => Ok((zone, header)),
            _ => Err(ClientError::Crashed),
        }
    }

    /// Opens a zone with the master key. Fails as `Locked` when the master is not open.
    pub fn unlock_with_master(&self, zone_header: &[u8]) -> Result<String, ClientError> {
        match self.call(Request::UnlockWithMaster { header: to_hex(zone_header) }, &[])? {
            (Reply::Unlocked { zone }, _) => Ok(zone),
            _ => Err(ClientError::Crashed),
        }
    }

    /// The header of a zone from another library, which is unlocked, made to open with the master key that is unlocked.
    pub fn adopt_zone(&self, zone_header: &[u8]) -> Result<Vec<u8>, ClientError> {
        self.call(Request::AdoptZone { header: to_hex(zone_header) }, &[]).map(|(_, bytes)| bytes)
    }

    /// Changes the master password. Checks the old one; returns the new master header to store.
    pub fn change_master_password(&self, master_header: &[u8], old: &[u8], new: &[u8], kdf: Kdf) -> Result<Vec<u8>, ClientError> {
        let payload = crate::pack(old, new);
        self.call(Request::ChangeMasterPassword { header: to_hex(master_header), kdf }, &payload).map(|(_, bytes)| bytes)
    }

    /// Sets (`Some(kdf)`) or removes (`None`) a zone's own password. `current` is the zone's own password or, if
    /// `master_header` is given, the master password. Returns the new zone header to store.
    pub fn change_zone_password(
        &self,
        zone_header: &[u8],
        master_header: Option<&[u8]>,
        current: &[u8],
        new: &[u8],
        kdf: Option<Kdf>,
    ) -> Result<Vec<u8>, ClientError> {
        let payload = crate::pack(current, new);
        let request = Request::ChangeZonePassword { header: to_hex(zone_header), master_header: master_header.map(to_hex), kdf };
        self.call(request, &payload).map(|(_, bytes)| bytes)
    }

    /// The header and key of a new backup, once `password` is known to be the master password. It will also open the backup.
    pub fn create_backup(&self, master_header: &[u8], password: &[u8], kdf: Kdf) -> Result<(BackupHeader, SecretKey), ClientError> {
        let (_, bytes) = self.call(Request::CreateBackup { master_header: to_hex(master_header), kdf }, password)?;
        let bytes = Zeroizing::new(bytes);
        let (header, key) = bytes.split_at_checked(HEADER_LEN).ok_or(ClientError::Crashed)?;
        let header = header.try_into().ok().and_then(|h| BackupHeader::decode(h).ok()).ok_or(ClientError::Crashed)?;
        Ok((header, secret_key(key)?))
    }

    /// The key of an existing backup.
    pub fn open_backup(&self, header: &BackupHeader, password: &[u8]) -> Result<SecretKey, ClientError> {
        let (_, bytes) = self.call(Request::OpenBackup { header: to_hex(&header.encode()) }, password)?;
        secret_key(&Zeroizing::new(bytes))
    }

    pub fn lock(&self, zone: &str) -> Result<(), ClientError> {
        self.call(Request::Lock { zone: zone.to_owned() }, &[]).map(drop)
    }

    /// Forgets the master key but not the zones opened with it. Use it as soon as the zone is open: the
    /// master key has no reason to stay in memory.
    pub fn lock_master(&self) -> Result<(), ClientError> {
        self.call(Request::LockMaster, &[]).map(drop)
    }

    pub fn lock_all(&self) -> Result<(), ClientError> {
        self.call(Request::LockAll, &[]).map(drop)
    }

    /// A new file key for `file`, wrapped by the zone key. Safe to store in the index.
    pub fn new_file_key(&self, zone: &str, file: &str) -> Result<Vec<u8>, ClientError> {
        self.call(Request::NewFileKey { zone: zone.to_owned(), file: file.to_owned() }, &[]).map(|(_, bytes)| bytes)
    }

    /// The file key of `file`, wrapped by the key of zone `to` instead of the one of `zone`.
    pub fn rewrap(&self, zone: &str, to: &str, file: &str, wrapped_key: &[u8]) -> Result<Vec<u8>, ClientError> {
        let request = Request::Rewrap { zone: zone.to_owned(), to: to.to_owned(), file: file.to_owned(), key: to_hex(wrapped_key) };
        self.call(request, &[]).map(|(_, bytes)| bytes)
    }

    pub fn seal(&self, zone: &str, file: &str, stream: Stream, wrapped_key: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, ClientError> {
        let request = Request::Seal { zone: zone.to_owned(), file: file.to_owned(), stream, key: to_hex(wrapped_key) };
        self.call(request, plaintext).map(|(_, bytes)| bytes)
    }

    pub fn open(&self, zone: &str, file: &str, stream: Stream, wrapped_key: &[u8], container: &[u8]) -> Result<Vec<u8>, ClientError> {
        let request = Request::Open { zone: zone.to_owned(), file: file.to_owned(), stream, key: to_hex(wrapped_key) };
        self.call(request, container).map(|(_, bytes)| bytes)
    }

    /// Starts sealing the content of a file that comes in pieces.
    pub fn begin_seal(&self, zone: &str, file: &str, wrapped_key: &[u8]) -> Result<Sealing<'_>, ClientError> {
        let (_, id) = self.call(Request::SealBegin { zone: zone.to_owned(), file: file.to_owned(), key: to_hex(wrapped_key) }, &[])?;
        Ok(Sealing { client: self, id: id.try_into().map(u64::from_le_bytes).map_err(|_| ClientError::Crashed)?, ended: false })
    }

    /// Opens consecutive whole blocks of a file's content.
    pub fn open_blocks(&self, zone: &str, file: &str, wrapped_key: &[u8], part: SealedPart<'_>) -> Result<Vec<u8>, ClientError> {
        let request = Request::OpenBlocks {
            zone: zone.to_owned(),
            file: file.to_owned(),
            key: to_hex(wrapped_key),
            header: to_hex(part.header),
            len: part.container_len,
            first: part.first,
        };
        self.call(request, part.blocks).map(|(_, bytes)| bytes)
    }

    /// The zone's SQLCipher raw key. Wiped when dropped.
    pub fn index_key(&self, zone: &str) -> Result<Zeroizing<Vec<u8>>, ClientError> {
        self.call(Request::IndexKey { zone: zone.to_owned() }, &[]).map(|(_, bytes)| Zeroizing::new(bytes))
    }

    /// Whether a guardian ended by itself, or had to be ended, since the last time this was asked: the zones it had
    /// open are locked, whatever the caller believes. It does not wait for a call that is running.
    pub fn was_lost(&self) -> bool {
        if let Ok(mut slot) = self.running.try_lock()
            && slot.as_mut().is_some_and(|running| !matches!(running.child.try_wait(), Ok(None)))
        {
            *slot = None;
            return true;
        }
        self.lost.swap(false, Ordering::SeqCst)
    }

    fn spawn(&self) -> Result<Running, ClientError> {
        let mut child =
            Command::new(&self.program).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| ClientError::Unavailable)?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            kill(&mut child);
            return Err(ClientError::Unavailable);
        };
        let Ok(confinement) = confine(&child) else {
            kill(&mut child);
            return Err(ClientError::Unavailable);
        };
        Ok(Running { child, _confinement: confinement, stdin, stdout: BufReader::new(stdout) })
    }

    fn call(&self, request: Request, payload: &[u8]) -> Result<(Reply, Vec<u8>), ClientError> {
        let mut slot: MutexGuard<'_, Option<Running>> = self.running.lock().unwrap_or_else(|p| p.into_inner());
        let Running { mut child, _confinement, mut stdin, mut stdout } = match slot.take() {
            Some(running) => running,
            None => self.spawn()?,
        };
        // The pipes move to a helper thread, so a guardian that stops answering cannot hold this one past the deadline.
        let (tx, rx) = mpsc::channel();
        let sent = Zeroizing::new(payload.to_vec());
        thread::spawn(move || {
            let outcome = write_frame(&mut stdin, &request, &sent, MAX_PAYLOAD).and_then(|()| read_frame::<_, Reply>(&mut stdout, MAX_PAYLOAD));
            let _ = tx.send((stdin, stdout, outcome));
        });
        match rx.recv_timeout(self.deadline) {
            Ok((stdin, stdout, Ok(Some((reply, bytes))))) => {
                *slot = Some(Running { child, _confinement, stdin, stdout });
                match reply {
                    Reply::Failed { failure } => Err(ClientError::Refused(failure)),
                    reply => Ok((reply, bytes)),
                }
            }
            Ok(_) => {
                self.lost.store(true, Ordering::SeqCst);
                kill(&mut child);
                Err(ClientError::Crashed)
            }
            Err(_) => {
                self.lost.store(true, Ordering::SeqCst);
                kill(&mut child);
                Err(ClientError::Timeout)
            }
        }
    }
}

/// A file being sealed in pieces. What the calls return, joined in order, is its container. Locking the zone ends it: the
/// next piece is refused as `Locked`.
pub struct Sealing<'a> {
    client: &'a GuardianClient,
    id: u64,
    ended: bool,
}

impl Sealing<'_> {
    pub fn write(&mut self, plaintext: &[u8]) -> Result<Vec<u8>, ClientError> {
        self.client.call(Request::SealMore { sealing: self.id }, plaintext).map(|(_, bytes)| bytes)
    }

    pub fn finish(mut self) -> Result<Vec<u8>, ClientError> {
        self.ended = true;
        self.client.call(Request::SealEnd { sealing: self.id }, &[]).map(|(_, bytes)| bytes)
    }
}

impl Drop for Sealing<'_> {
    fn drop(&mut self) {
        if !self.ended {
            let _ = self.client.call(Request::SealDrop { sealing: self.id }, &[]);
        }
    }
}

impl Drop for GuardianClient {
    fn drop(&mut self) {
        if let Some(Running { mut child, stdin, .. }) = self.running.lock().unwrap_or_else(|p| p.into_inner()).take() {
            // Closing its input is how it is told to stop; kill if it lingers.
            drop(stdin);
            kill(&mut child);
        }
    }
}
