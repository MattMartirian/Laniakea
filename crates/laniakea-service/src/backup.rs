//! Making and restoring backups (docs/backup.md): the core reads and writes the library, the key guardian checks the
//! password, and this ties them to one encrypted file. One at a time, in the background, with progress and a way to stop.

use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use laniakea_core::{BackupInfo, BackupParts, Error as CoreError, Layout, Library, Settings, check_backup, load_header, restore_backup};
use laniakea_crypto::backup::{self as sealed, BackupHeader};
use laniakea_crypto::keys::SecretKey;
use laniakea_guardian::client::ClientError;
use laniakea_guardian::{Failure, is_master_header};
use serde::Serialize;
use zeroize::Zeroizing;

use crate::config::Config;
use crate::protected::{DEFAULT_KDF, add_missing_zones, switch_library};
use crate::state::{Shared, State};

/// The two settings files a backup carries: the service's, and the window's own (view, theme, shortcuts).
const SERVICE_SETTINGS: &str = "service.json";
const WINDOW_SETTINGS: &str = "window.json";
/// Free space left untouched on the drive a backup is written to or restored on.
const RESERVE: u64 = 256 * 1024 * 1024;

/// Why one did not happen or did not finish. Codes only (INV-S15).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    WrongPassword,
    /// Another one is running.
    Busy,
    InvalidPath,
    /// The destination is inside the library it would copy.
    InsideLibrary,
    /// The folder to restore into has something in it.
    NotEmpty,
    NoSpace,
    NothingPicked,
    /// It is not a backup, or it is damaged.
    Damaged,
    TooNew,
    /// Some files could not be read whole.
    Incomplete,
    Cancelled,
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
            Problem::NotEmpty => "folder_not_empty",
            Problem::NoSpace => "folder_no_space",
            Problem::NothingPicked => "backup_nothing_picked",
            Problem::Damaged => "backup_damaged",
            Problem::TooNew => "backup_too_new",
            Problem::Incomplete => "backup_incomplete",
            Problem::Cancelled => "cancelled",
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
            CoreError::Io(std::io::ErrorKind::StorageFull) => Problem::NoSpace,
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

/// What is being done right now. Reading back what was written is a step of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    Copying,
    Checking,
    Restoring,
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
}

#[derive(Default)]
pub struct Desk {
    progress: Mutex<Option<Progress>>,
    done: AtomicU64,
    stop: AtomicBool,
    holding: AtomicBool,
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
        *slot = Some(Progress { restore, step, total: 0, done: 0, finished: false, error: None, unread: Vec::new(), window: None });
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

    fn watch(&self) -> impl FnMut(u64) -> laniakea_core::Result<()> {
        |n| {
            self.done.fetch_add(n, Ordering::Relaxed);
            if self.stop.load(Ordering::Relaxed) { Err(CoreError::Cancelled) } else { Ok(()) }
        }
    }
}

/// Which calls move, add or delete files. They would wait for the whole copy, so they are refused meanwhile.
pub fn needs_files(path: &str) -> bool {
    let changes = ["/items/move", "/items/undo-move", "/jobs/", "/scan", "/library", "/trash/restore", "/trash/purge", "/trash/empty"];
    changes.iter().any(|p| path.starts_with(p)) || path == "/folders" || (path.starts_with("/folders/") && path.ends_with("/rename"))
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

/// Lets the library's files move again, however the copy ends.
struct Hold<'a>(&'a AtomicBool);

impl Drop for Hold<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn copy(state: &State, library: &Library, request: &Create, header: &BackupHeader, key: &SecretKey, partial: &Path) -> Result<(), Problem> {
    state.backup.holding.store(true, Ordering::SeqCst);
    let _hold = Hold(&state.backup.holding);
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

pub struct Restore {
    pub path: PathBuf,
    pub password: Zeroizing<Vec<u8>>,
    /// The empty folder for the library. Not needed when the backup only has settings.
    pub folder: Option<PathBuf>,
}

/// Checks the password and the folder, then restores in the background. Blocking until it starts.
pub fn restore(state: &Shared, request: Restore) -> Result<(), Problem> {
    let (header, key) = open(state, &request.path, &request.password)?;
    let info = laniakea_core::read_backup_info(&mut content(&request.path, &header, &key)?)?;
    if info.parts.has_library() {
        let folder = request.folder.as_deref().filter(|f| f.is_absolute()).ok_or(Problem::InvalidPath)?;
        if folder.is_file() {
            return Err(Problem::InvalidPath);
        }
        if !laniakea_core::can_restore_into(folder) {
            return Err(Problem::NotEmpty);
        }
        if !has_room(folder, info.bytes) {
            return Err(Problem::NoSpace);
        }
    }
    state.backup.claim(true)?;
    let state = state.clone();
    std::thread::spawn(move || {
        let end = bring_back(&state, &request, &info, &header, &key);
        state.backup.finish(end);
    });
    Ok(())
}

/// Answers with the window's settings, if the backup had them.
fn bring_back(state: &Arc<State>, request: &Restore, info: &BackupInfo, header: &BackupHeader, key: &SecretKey) -> Result<Option<String>, Problem> {
    state.backup.step(Step::Checking, info.bytes);
    let (_, settings) = check_backup(&mut content(&request.path, header, key)?, &mut state.backup.watch())?;
    let mut config = restored_config(&settings, Config::load(&state.config_path));
    if let Some(folder) = request.folder.as_deref().filter(|_| info.parts.has_library()) {
        state.backup.step(Step::Restoring, info.bytes);
        restore_backup(&mut content(&request.path, header, key)?, folder, &mut state.backup.watch())?;
        // Opened first of all: an older backup is brought up to date here.
        let library = Library::open(folder)?;
        // The backup opened with the master password of its day, which is the one its own headers know.
        add_missing_zones(&state.guardian, &Layout::new(folder), &request.password).map_err(|_| Problem::Failed)?;
        config.library = Some(library.root().to_owned());
        switch_library(state, library);
    }
    config.save(&state.config_path)?;
    state.master_unlocks_single.store(config.master_unlocks_single, Ordering::Relaxed);
    Ok(settings.into_iter().find(|(name, _)| name == WINDOW_SETTINGS).and_then(|(_, bytes)| String::from_utf8(bytes).ok()))
}

/// The settings to go on with: the backup's if it has them, but always the library this computer has now.
fn restored_config(settings: &Settings, current: Config) -> Config {
    let found = settings.iter().find(|(name, _)| name == SERVICE_SETTINGS).and_then(|(_, bytes)| serde_json::from_slice::<Config>(bytes).ok());
    match found {
        Some(config) => Config { library: current.library, ..config },
        None => current,
    }
}
