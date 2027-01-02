//! Shared service state: the open library and the client sessions.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};

use laniakea_core::{Layout, Library, ZoneKind};
use laniakea_guardian::client::GuardianClient;
use tokio::sync::{Semaphore, watch};

use crate::config::Config;
use crate::jobs::Jobs;
use crate::open_zones::OpenZones;

pub struct State {
    pub origin: String,
    pub host: String,
    pub config_path: PathBuf,
    pub default_library: PathBuf,
    /// `default_library` is the only one this program uses (see `Options::portable`).
    pub portable: bool,
    pub library: RwLock<Option<Arc<Library>>>,
    /// Single-use secret that turns the desktop window into a session.
    pub launch_token: Mutex<Option<String>>,
    /// Session ids handed out as cookies. Sessions will hold the zones each
    /// client unlocked (INV-S3); today they only prove the client is ours.
    pub sessions: Mutex<HashSet<String>>,
    /// Bounds how many thumbnails render at once, so scrolling a big folder
    /// cannot take every core.
    pub thumb_jobs: Arc<Semaphore>,
    /// How many of them that is.
    pub thumb_slots: usize,
    /// Imports and deletes running in the background.
    pub jobs: Jobs,
    /// Protected zones each session opened.
    pub open_zones: OpenZones,
    /// The key guardian: the only process that holds zone keys.
    pub guardian: GuardianClient,
    /// The guardian's id of each zone while it is open, so it can be locked there.
    pub zone_ids: Mutex<HashMap<ZoneKind, String>>,
    /// Held while zones open or close and while the library changes, so an unlock that is still running cannot
    /// leave a zone of the old library open, or its key in the guardian, after the switch.
    pub zone_gate: tokio::sync::Mutex<()>,
    /// Whether the master password may open a single zone (settings; "Unlock all" ignores it).
    pub master_unlocks_single: AtomicBool,
    /// A first-run setup is running, so a second call is refused.
    pub setup_busy: AtomicBool,
    /// How long the app has not been used, for the zones to lock.
    pub idle: crate::auto_lock::Idle,
    /// The backup or restore under way, or how the last one ended.
    pub backup: crate::backup::Desk,
    /// True once the configured library is open, or known not to open. The API waits for it.
    ready: watch::Sender<bool>,
}

pub type Shared = Arc<State>;

impl State {
    /// A service that answers at `addr`, with no library open yet.
    pub fn new(addr: SocketAddr, config_path: PathBuf, default_library: PathBuf, portable: bool, launch_token: String) -> State {
        // As many as the window asks for at once (`ui/src/lib/thumb-queue.ts`).
        let thumb_slots = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1).clamp(1, 5));
        State {
            origin: format!("http://{addr}"),
            host: addr.to_string(),
            master_unlocks_single: AtomicBool::new(Config::load(&config_path).master_unlocks_single),
            config_path,
            default_library,
            portable,
            library: RwLock::new(None),
            launch_token: Mutex::new(Some(launch_token)),
            sessions: Default::default(),
            thumb_jobs: Arc::new(Semaphore::new(thumb_slots)),
            thumb_slots,
            jobs: Default::default(),
            open_zones: Default::default(),
            guardian: GuardianClient::discover(),
            zone_ids: Default::default(),
            zone_gate: Default::default(),
            setup_busy: AtomicBool::new(false),
            idle: Default::default(),
            backup: Default::default(),
            ready: watch::Sender::new(false),
        }
    }

    /// Lets the API answer: the start is over.
    pub fn set_ready(&self) {
        self.ready.send_replace(true);
    }

    /// Makes the API wait again, while one library takes the place of another in the same folder.
    pub fn set_waiting(&self) {
        self.ready.send_replace(false);
    }

    /// Waits for the start to be over.
    pub async fn wait_ready(&self) {
        // It cannot fail: the sender lives in this same state.
        let _ = self.ready.subscribe().wait_for(|ready| *ready).await;
    }

    pub fn library(&self) -> Option<Arc<Library>> {
        self.library.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn set_library(&self, library: Library) {
        self.put_library(Arc::new(library));
    }

    pub fn put_library(&self, library: Arc<Library>) {
        *self.library.write().unwrap_or_else(|p| p.into_inner()) = Some(library);
    }

    /// Leaves the service without a library, and gives it to the caller.
    pub fn take_library(&self) -> Option<Arc<Library>> {
        self.library.write().unwrap_or_else(|p| p.into_inner()).take()
    }
}

impl State {
    /// Where the library is, if it is known. The portable program does not go by the path it wrote down: its drive may have
    /// another letter today.
    pub fn configured_library(&self) -> Option<PathBuf> {
        if self.portable { Some(self.default_library.clone()) } else { Config::load(&self.config_path).library }
    }

    /// Whether this program may use the library in `root`: the portable one only has its own.
    pub fn may_use(&self, root: &Path) -> bool {
        !self.portable || root == self.default_library
    }

    /// True once the open library has its master password: first-run setup is done. With no library open
    /// (first run, or one that failed to open) it is false.
    pub fn is_set_up(&self) -> bool {
        self.library().is_some_and(|library| crate::protected::is_set_up(&Layout::new(library.root())))
    }
}

/// 32 random bytes as hex.
pub fn secret() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the OS random source must work");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Compares secrets without stopping at the first different byte.
pub fn same_secret(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}
