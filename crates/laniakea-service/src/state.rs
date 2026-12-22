//! Shared service state: the open library and the client sessions.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicBool;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use laniakea_core::{Layout, Library, ZoneKind};
use laniakea_guardian::client::GuardianClient;
use tokio::sync::Semaphore;

use crate::jobs::Jobs;
use crate::prototype_zones::OpenZones;


pub struct State {
    pub origin: String,
    pub host: String,
    pub config_path: PathBuf,
    pub default_library: PathBuf,
    pub library: RwLock<Option<Arc<Library>>>,
    /// Single-use secret that turns the desktop window into a session.
    pub launch_token: Mutex<Option<String>>,
    /// Session ids handed out as cookies. Sessions will hold the zones each
    /// client unlocked (INV-S3); today they only prove the client is ours.
    pub sessions: Mutex<HashSet<String>>,
    /// Bounds how many thumbnails render at once, so scrolling a big folder
    /// cannot take every core.
    pub thumb_jobs: Semaphore,
    /// Imports and deletes running in the background.
    pub jobs: Jobs,
    /// Protected zones each session opened.
    pub open_zones: OpenZones,
    /// The key guardian: the only process that holds zone keys.
    pub guardian: GuardianClient,
    /// The guardian's id of each zone while it is open, so it can be locked there.
    pub zone_ids: Mutex<HashMap<ZoneKind, String>>,
    /// Whether the master password may open a single zone (settings; "Unlock all" ignores it).
    pub master_unlocks_single: AtomicBool,
}

pub type Shared = Arc<State>;

impl State {
    pub fn library(&self) -> Option<Arc<Library>> {
        self.library.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn set_library(&self, library: Library) {
        *self.library.write().unwrap_or_else(|p| p.into_inner()) = Some(Arc::new(library));
    }
}

impl State {
    /// What a freshly opened library needs before protected zones can work. Blocking: it may run Argon2id.
    ///
    /// Development builds set up the master key with the placeholder password `master` when the library has
    /// none, until the first-run wizard exists. A release build never does this: with no setup, no zone opens.
    pub fn prepare_protected(&self, root: &Path) {
        #[cfg(debug_assertions)]
        {
            let layout = Layout::new(root);
            if !crate::protected::is_set_up(&layout) {
                let _ = crate::protected::setup(&self.guardian, &layout, b"master", None, None, crate::protected::DEFAULT_KDF);
            }
        }
        #[cfg(not(debug_assertions))]
        let _ = root;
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
