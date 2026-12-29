//! Making and restoring backups (docs/backup.md): the core reads and writes the library, the key guardian checks the
//! password, and this ties them to one encrypted file. One at a time, in the background, with progress and a way to stop.

use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use laniakea_core::{
    BackupInfo, BackupParts, Error as CoreError, Layout, Library, Merged, Settings, check_backup, discard_incoming, incoming_dir, load_header, replace_library,
    restore_backup, store_header,
};
use laniakea_crypto::backup::{self as sealed, BackupHeader};
use laniakea_crypto::keys::SecretKey;
use laniakea_guardian::client::ClientError;
use laniakea_guardian::{Failure, is_master_header, is_zone_header};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::config::Config;
use crate::protected::{DEFAULT_KDF, JobSealer, SetupError, UnlockError, add_missing_zones, close_every_zone, is_master_password, switch_library, unlock_all};
use crate::state::{Shared, State};

/// The two settings files a backup carries: the service's, and the window's own (view, theme, shortcuts).
const SERVICE_SETTINGS: &str = "service.json";
const WINDOW_SETTINGS: &str = "window.json";
/// Free space left untouched on the drive a backup is written to or restored on.
const RESERVE: u64 = 256 * 1024 * 1024;
/// How long the requests that still use a library have to end before it is replaced.
const LAST_REQUESTS: Duration = Duration::from_secs(20);

/// Why one did not happen or did not finish. Codes only (INV-S15).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    WrongPassword,
    /// Another one is running.
    Busy,
    InvalidPath,
    /// The destination is inside the library it would copy.
    InsideLibrary,
    /// The backup is inside the library it would replace.
    WouldBeDeleted,
    /// The portable program only has the library beside it.
    Portable,
    /// The folder to restore into has something in it.
    NotEmpty,
    NoSpace,
    /// Another program has a file of the library open, so it could not be replaced.
    InUse,
    NothingPicked,
    /// It is not a backup, or it is damaged.
    Damaged,
    TooNew,
    /// Some files could not be read whole.
    Incomplete,
    Cancelled,
    /// A task is paused in the middle of its work with the files.
    JobPaused,
    Io,
    Failed,
}

impl Problem {
    pub fn code(self) -> &'static str {
        match self {
            Problem::WrongPassword => "wrong_password",
            Problem::Busy => "backup_running",
            Problem::InvalidPath => "invalid_path",
            Problem::InsideLibrary => "backup_inside_library",
            Problem::WouldBeDeleted => "backup_would_be_deleted",
            Problem::Portable => "portable_library",
            Problem::NotEmpty => "folder_not_empty",
            Problem::NoSpace => "folder_no_space",
            Problem::InUse => "library_in_use",
            Problem::NothingPicked => "backup_nothing_picked",
            Problem::Damaged => "backup_damaged",
            Problem::TooNew => "backup_too_new",
            Problem::Incomplete => "backup_incomplete",
            Problem::Cancelled => "cancelled",
            Problem::JobPaused => "job_paused",
            Problem::Io => "io",
            Problem::Failed => "backup_failed",
        }
    }
}

impl From<CoreError> for Problem {
    fn from(err: CoreError) -> Self {
        match err {
            CoreError::Cancelled => Problem::Cancelled,
            CoreError::VerifyFailed => Problem::Damaged,
            CoreError::FormatTooNew => Problem::TooNew,
            CoreError::NameTaken => Problem::NotEmpty,
            CoreError::NoSpace | CoreError::Io(std::io::ErrorKind::StorageFull) => Problem::NoSpace,
            CoreError::Io(_) => Problem::Io,
            _ => Problem::Failed,
        }
    }
}

impl From<std::io::Error> for Problem {
    fn from(err: std::io::Error) -> Self {
        CoreError::from(err).into()
    }
}

impl From<laniakea_crypto::Error> for Problem {
    fn from(err: laniakea_crypto::Error) -> Self {
        match err {
            laniakea_crypto::Error::UnsupportedVersion(_) => Problem::TooNew,
            laniakea_crypto::Error::Io(kind) => std::io::Error::from(kind).into(),
            _ => Problem::Damaged,
        }
    }
}

impl From<ClientError> for Problem {
    fn from(err: ClientError) -> Self {
        if err == ClientError::Refused(Failure::WrongPassword) { Problem::WrongPassword } else { Problem::Failed }
    }
}

impl From<SetupError> for Problem {
    fn from(err: SetupError) -> Self {
        if let SetupError::Guardian(err) = err { err.into() } else { Problem::Failed }
    }
}

/// What is being done right now. Reading back what was written is a step of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    Copying,
    Checking,
    Restoring,
    /// Adding what was restored to the library that is there.
    Merging,
}

/// What the window is told.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub restore: bool,
    pub step: Step,
    pub total: u64,
    pub done: u64,
    pub finished: bool,
    /// Why it ended without doing it.
    pub error: Option<&'static str>,
    /// Files that could not be read, by their path in the library.
    pub unread: Vec<String>,
    /// The window's settings a restore brought back.
    pub window: Option<String>,
    /// What was added to the library, when it was not replaced.
    pub merged: Option<Merged>,
}

#[derive(Default)]
pub struct Desk {
    progress: Mutex<Option<Progress>>,
    done: AtomicU64,
    stop: AtomicBool,
    holding: AtomicBool,
    holding_zones: AtomicBool,
}

impl Desk {
    fn progress(&self) -> std::sync::MutexGuard<'_, Option<Progress>> {
        self.progress.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Takes the desk, or says it is taken.
    fn claim(&self, restore: bool) -> Result<(), Problem> {
        let mut slot = self.progress();
        if slot.as_ref().is_some_and(|p| !p.finished) {
            return Err(Problem::Busy);
        }
        self.done.store(0, Ordering::SeqCst);
        self.stop.store(false, Ordering::SeqCst);
        let step = if restore { Step::Checking } else { Step::Copying };
        *slot = Some(Progress { restore, step, total: 0, done: 0, finished: false, error: None, unread: Vec::new(), window: None, merged: None });
        Ok(())
    }

    fn update(&self, change: impl FnOnce(&mut Progress)) {
        if let Some(progress) = self.progress().as_mut() {
            change(progress);
        }
    }

    fn step(&self, step: Step, total: u64) {
        self.done.store(0, Ordering::SeqCst);
        self.update(|p| (p.step, p.total) = (step, total));
    }

    fn finish(&self, end: Result<Option<String>, Problem>) {
        self.update(|p| {
            p.finished = true;
            match end {
                Ok(window) => p.window = window,
                Err(problem) => p.error = Some(problem.code()),
            }
        });
    }

    /// Gives the desk back as if nothing had been asked, for what fails before any work starts.
    fn release(&self) {
        *self.progress() = None;
    }

    pub fn view(&self) -> Option<Progress> {
        let mut view = self.progress().clone()?;
        view.done = self.done.load(Ordering::Relaxed);
        Some(view)
    }

    /// Forgets a finished one, with the settings it brought.
    pub fn dismiss(&self) {
        let mut slot = self.progress();
        if slot.as_ref().is_some_and(|p| p.finished) {
            *slot = None;
        }
    }

    pub fn cancel(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    /// Whether the files of the library have to stay where they are for now.
    pub fn holds_files(&self) -> bool {
        self.holding.load(Ordering::SeqCst)
    }

    /// Whether the protected zones have to stay closed for now: a restore is using them.
    pub fn holds_zones(&self) -> bool {
        self.holding_zones.load(Ordering::SeqCst)
    }

    fn watch(&self) -> impl FnMut(u64) -> laniakea_core::Result<()> {
        |n| {
            self.done.fetch_add(n, Ordering::Relaxed);
            if self.stop.load(Ordering::Relaxed) { Err(CoreError::Cancelled) } else { Ok(()) }
        }
    }
}

/// Which calls move, add or delete files. They would wait for the whole copy, so they are refused meanwhile.
pub fn needs_files(path: &str) -> bool {
    let changes = ["/jobs/", "/scan", "/library", "/trash/restore", "/trash/purge", "/trash/empty"];
    // What ends a transfer that the copy is waiting for is let through.
    let ends = path == "/jobs/cancel" || path == "/jobs/resume";
    changes.iter().any(|p| path.starts_with(p) && !ends)
        || path == "/folders"
        || path.starts_with("/vaults/")
        || (path.starts_with("/folders/") && path.ends_with("/rename"))
}

/// Which calls open a protected zone or change its password.
pub fn needs_zones(path: &str) -> bool {
    path.starts_with("/unlock") || path.starts_with("/vaults/") || (path.starts_with("/protected/") && path.ends_with("-password"))
}

/// Whether the drive that holds `path` has `bytes` to spare. One that does not say counts as having them.
fn has_room(path: &Path, bytes: u64) -> bool {
    let there = path.ancestors().find(|p| p.is_dir());
    there.and_then(|p| fs4::available_space(p).ok()).is_none_or(|free| free >= bytes.saturating_add(RESERVE))
}

pub struct Create {
    pub path: PathBuf,
    pub password: Zeroizing<Vec<u8>>,
    pub parts: BackupParts,
    /// The window's settings, as it wants them back.
    pub window: String,
}

/// Checks the request and the master password, then makes the backup in the background. Blocking until it starts.
pub fn create(state: &Shared, request: Create) -> Result<(), Problem> {
    let library = state.library().ok_or(Problem::Failed)?;
    if request.parts.is_empty() {
        return Err(Problem::NothingPicked);
    }
    let folder = request.path.parent().filter(|_| request.path.is_absolute()).ok_or(Problem::InvalidPath)?;
    let (folder, root) = (fs::canonicalize(folder).map_err(|_| Problem::InvalidPath)?, fs::canonicalize(library.root())?);
    if request.path.file_name().is_none() || request.path.is_dir() {
        return Err(Problem::InvalidPath);
    }
    if folder.starts_with(root) {
        return Err(Problem::InsideLibrary);
    }
    refuse_paused(state)?;
    state.backup.claim(false)?;
    let master = load_header(&Layout::new(library.root()).master_header(), is_master_header).map_err(Problem::from);
    let opened = master.and_then(|master| Ok(state.guardian.create_backup(&master, &request.password, DEFAULT_KDF)?));
    let (header, key) = opened.inspect_err(|_| state.backup.release())?;
    let state = state.clone();
    std::thread::spawn(move || {
        let end = make(&state, &library, &request, &header, &key);
        state.backup.finish(end.map(|()| None));
    });
    Ok(())
}

fn make(state: &State, library: &Library, request: &Create, header: &BackupHeader, key: &SecretKey) -> Result<(), Problem> {
    let mut name = request.path.as_os_str().to_owned();
    name.push(".part");
    let partial = PathBuf::from(name);
    let made = (|| {
        copy(state, library, request, header, key, &partial)?;
        // Read back from the disk before calling it a backup.
        state.backup.step(Step::Checking, fs::metadata(&partial)?.len());
        check_backup(&mut content(&partial, header, key)?, &mut state.backup.watch())?;
        Ok(fs::rename(&partial, &request.path)?)
    })();
    if made.is_err() {
        let _ = fs::remove_file(&partial);
    }
    made
}

/// Lets the library's files move again, or its zones open, however the work ends.
struct Hold<'a>(&'a AtomicBool);

impl<'a> Hold<'a> {
    fn on(flag: &'a AtomicBool) -> Self {
        flag.store(true, Ordering::SeqCst);
        Hold(flag)
    }
}

impl Drop for Hold<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// A paused task has the files of the library, and could have them for ever.
fn refuse_paused(state: &State) -> Result<(), Problem> {
    if state.jobs.any_paused() { Err(Problem::JobPaused) } else { Ok(()) }
}

fn copy(state: &State, library: &Library, request: &Create, header: &BackupHeader, key: &SecretKey, partial: &Path) -> Result<(), Problem> {
    let _hold = Hold::on(&state.backup.holding);
    // From here on none can be paused.
    refuse_paused(state)?;
    let backup = {
        // No zone opens or closes while the indexes are copied.
        let _gate = state.zone_gate.blocking_lock();
        library.begin_backup(request.parts)?
    };
    let info = backup.measure()?;
    if !has_room(partial, info.bytes) {
        return Err(Problem::NoSpace);
    }
    state.backup.step(Step::Copying, info.bytes);
    // Where the library lives means nothing on another computer, and the restore sets it.
    let config = serde_json::to_vec(&Config { library: None, ..Config::load(&state.config_path) }).expect("plain struct");
    let settings = [(SERVICE_SETTINGS, config.as_slice()), (WINDOW_SETTINGS, request.window.as_bytes())];
    let mut out = sealed::write(BufWriter::with_capacity(1 << 20, File::create(partial)?), header, key)?;
    let unread = backup.write(&info, &settings, &mut out, &mut state.backup.watch())?;
    let mut file = out.finish()?;
    file.flush()?;
    file.get_ref().sync_all()?;
    if !unread.is_empty() {
        state.backup.update(|p| p.unread = unread);
        return Err(Problem::Incomplete);
    }
    Ok(())
}

/// The content of a backup file.
fn content(path: &Path, header: &BackupHeader, key: &SecretKey) -> Result<impl Read, Problem> {
    Ok(sealed::read(BufReader::with_capacity(1 << 20, File::open(path)?), header, key)?)
}

fn open(state: &State, path: &Path, password: &[u8]) -> Result<(BackupHeader, SecretKey), Problem> {
    if !path.is_absolute() || !path.is_file() {
        return Err(Problem::InvalidPath);
    }
    let header = sealed::read_header(&mut File::open(path)?)?;
    let key = state.guardian.open_backup(&header, password)?;
    Ok((header, key))
}

/// What a backup says it holds. Quick: only its beginning is read, so it may still turn out to be damaged.
pub fn inspect(state: &State, path: &Path, password: &[u8]) -> Result<BackupInfo, Problem> {
    let (header, key) = open(state, path, password)?;
    Ok(laniakea_core::read_backup_info(&mut content(path, &header, &key)?)?)
}

/// Where a restored library goes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Into {
    /// An empty folder, which the app then uses.
    #[default]
    Folder,
    /// The place of the current library, which is deleted.
    Replace,
    /// The current library, which keeps all it has.
    Merge,
}

pub struct Restore {
    pub path: PathBuf,
    pub password: Zeroizing<Vec<u8>>,
    pub into: Into,
    /// The empty folder, for [`Into::Folder`]. Not needed when the backup only has settings.
    pub folder: Option<PathBuf>,
    /// The master password of the current library, for the other two. Without it, the one of the backup is tried.
    pub current: Option<Zeroizing<Vec<u8>>>,
}

impl Restore {
    fn current(&self) -> &[u8] {
        self.current.as_ref().unwrap_or(&self.password)
    }
}

/// Checks the passwords and the folder, then restores in the background. Blocking until it starts.
pub fn restore(state: &Shared, request: Restore) -> Result<(), Problem> {
    let (header, key) = open(state, &request.path, &request.password)?;
    let info = laniakea_core::read_backup_info(&mut content(&request.path, &header, &key)?)?;
    if info.parts.has_library() {
        let current;
        let folder = if request.into == Into::Folder {
            let folder = request.folder.as_deref().filter(|f| f.is_absolute() && !f.is_file()).ok_or(Problem::InvalidPath)?;
            if !state.may_use(folder) {
                return Err(Problem::Portable);
            }
            if !laniakea_core::can_restore_into(folder) {
                return Err(Problem::NotEmpty);
            }
            folder
        } else {
            current = state.library().ok_or(Problem::Failed)?;
            is_master_password(&state.guardian, &Layout::new(current.root()), request.current())?;
            // The old library goes with everything in it, and the backup would go too.
            if request.into == Into::Replace && fs::canonicalize(&request.path)?.starts_with(fs::canonicalize(current.root())?) {
                return Err(Problem::WouldBeDeleted);
            }
            current.root()
        };
        // Both are there at once until the end, whatever is done with them.
        if !has_room(folder, info.bytes) {
            return Err(Problem::NoSpace);
        }
    }
    refuse_paused(state)?;
    state.backup.claim(true)?;
    let state = state.clone();
    std::thread::spawn(move || {
        let end = bring_back(&state, &request, &info, &header, &key);
        state.backup.finish(end);
    });
    Ok(())
}

/// Answers with the window's settings, if the backup had them and they are to be used.
fn bring_back(state: &Arc<State>, request: &Restore, info: &BackupInfo, header: &BackupHeader, key: &SecretKey) -> Result<Option<String>, Problem> {
    state.backup.step(Step::Checking, info.bytes);
    let (_, settings) = check_backup(&mut content(&request.path, header, key)?, &mut state.backup.watch())?;
    let mut library = Config::load(&state.config_path).library;
    if info.parts.has_library() {
        match request.into {
            Into::Folder => {
                let folder = request.folder.as_deref().ok_or(Problem::InvalidPath)?;
                let restored = unpack(state, request, info, header, key, folder)?;
                library = Some(restored.root().to_owned());
                switch_library(state, restored);
            }
            Into::Replace | Into::Merge => {
                let _files = Hold::on(&state.backup.holding);
                refuse_paused(state)?;
                let current = state.library().ok_or(Problem::Failed)?;
                let root = current.root().to_owned();
                let incoming = incoming_dir(&root);
                discard_incoming(&root)?;
                let done = unpack(state, request, info, header, key, &incoming).and_then(|restored| {
                    if request.into == Into::Merge {
                        return merge(state, request, &current, &restored).map(|merged| state.backup.update(|p| p.merged = Some(merged)));
                    }
                    drop((restored, current));
                    replace(state, &root)
                });
                let _ = discard_incoming(&root);
                done?;
            }
        }
        if request.into == Into::Merge {
            // What is here stays as it is, and that goes for the settings too.
            return Ok(None);
        }
    }
    let config = Config { library, ..restored_config(&settings, Config::load(&state.config_path)) };
    config.save(&state.config_path)?;
    state.master_unlocks_single.store(config.master_unlocks_single, Ordering::Relaxed);
    Ok(settings.into_iter().find(|(name, _)| name == WINDOW_SETTINGS).and_then(|(_, bytes)| String::from_utf8(bytes).ok()))
}

/// Restores the library of a backup into an empty folder and opens it, so whatever is wrong with it shows here.
fn unpack(state: &State, request: &Restore, info: &BackupInfo, header: &BackupHeader, key: &SecretKey, folder: &Path) -> Result<Library, Problem> {
    state.backup.step(Step::Restoring, info.bytes);
    restore_backup(&mut content(&request.path, header, key)?, folder, &mut state.backup.watch())?;
    // Opened first of all: an older backup is brought up to date here.
    let library = Library::open(folder)?;
    // The backup opened with the master password of its day, which is the one its own headers know.
    add_missing_zones(&state.guardian, &Layout::new(folder), &request.password).map_err(|_| Problem::Failed)?;
    Ok(library)
}

/// Lets the API answer again, however the swap ends.
struct Pause<'a>(&'a State);

impl Drop for Pause<'_> {
    fn drop(&mut self) {
        self.0.set_ready();
    }
}

/// Puts the library that was just unpacked in the place of the current one. Whatever fails, the app ends with the one
/// that is in place open.
fn replace(state: &State, root: &Path) -> Result<(), Problem> {
    // From here on it is not stopped halfway: requests wait for the moment it takes.
    state.set_waiting();
    let _pause = Pause(state);
    let _gate = state.zone_gate.blocking_lock();
    let old = state.take_library().ok_or(Problem::Failed)?;
    close_every_zone(state, Some(&old));
    let started = Instant::now();
    let mut old = Some(old);
    while let Some(library) = old.take() {
        match Arc::try_unwrap(library) {
            // Closed, and its files with it.
            Ok(library) => drop(library),
            Err(library) if started.elapsed() > LAST_REQUESTS => {
                state.put_library(library);
                return Err(Problem::InUse);
            }
            Err(library) => {
                old = Some(library);
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
    match replace_library(root) {
        Ok(library) => {
            state.set_library(library);
            Ok(())
        }
        Err(err) => {
            state.set_library(Library::open(root)?);
            Err(if matches!(err, CoreError::Io(std::io::ErrorKind::PermissionDenied)) { Problem::InUse } else { err.into() })
        }
    }
}

/// Opens every protected zone of a library for the length of a job.
fn open_zones<'a>(state: &'a State, library: &Library, password: &[u8]) -> Result<JobSealer<'a>, Problem> {
    let mut zones = Vec::new();
    unlock_all(&state.guardian, library, password, &mut zones).map_err(|err| match err {
        UnlockError::WrongPassword => Problem::WrongPassword,
        _ => Problem::Failed,
    })?;
    Ok(JobSealer { guardian: &state.guardian, zones })
}

/// Adds what is in `other` to the current library. Its zones close for the user first and stay closed until it ends: it
/// needs all of them open, and what one of them has must not be reached through a window that did not open it.
fn merge(state: &State, request: &Restore, current: &Library, other: &Library) -> Result<Merged, Problem> {
    let _zones = Hold::on(&state.backup.holding_zones);
    {
        let _gate = state.zone_gate.blocking_lock();
        close_every_zone(state, Some(current));
    }
    let done = (|| {
        let to = open_zones(state, current, request.current())?;
        let from = open_zones(state, other, &request.password)?;
        let plan = current.plan_merge(other)?;
        state.backup.step(Step::Merging, plan.bytes);
        // A folder with a password that comes whole keeps it, and the master password of this library opens it from now on.
        let master = load_header(&Layout::new(current.root()).master_header(), is_master_header)?;
        state.guardian.unlock_master(&master, request.current())?;
        let rekey = |path: &Path| {
            let header = state.guardian.adopt_zone(&load_header(path, is_zone_header)?).map_err(|_| CoreError::VerifyFailed)?;
            store_header(path, &header)
        };
        Ok(current.merge(other, plan, (&from, &to), &rekey, &mut state.backup.watch())?)
    })();
    close_every_zone(state, Some(current));
    done
}

/// The settings to go on with: the backup's if it has them, but always the library this computer has now.
fn restored_config(settings: &Settings, current: Config) -> Config {
    let found = settings.iter().find(|(name, _)| name == SERVICE_SETTINGS).and_then(|(_, bytes)| serde_json::from_slice::<Config>(bytes).ok());
    match found {
        Some(config) => Config { library: current.library, ..config },
        None => current,
    }
}
