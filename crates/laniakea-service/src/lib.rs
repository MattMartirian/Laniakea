//! Laniakea service: the Axum HTTP layer over `laniakea-core` (GDD 6.2).
//!
//! It listens on loopback only. The desktop shell starts it, then opens the
//! single-use launch URL in its window; see `guard` for the access rules.

mod api;
mod assets;
mod auto_lock;
mod backup;
mod config;
mod guard;
mod jobs;
mod open_zones;
mod protected;
mod range;
mod setup;
mod state;

use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::middleware::from_fn_with_state;
use axum::routing::get;
use tokio::net::TcpListener;

pub use auto_lock::{AutoLock, Leaving};
pub use config::Config;
use state::{State, secret};

/// Preferred port, so the UI keeps its origin (and its saved view settings)
/// between runs. If it is taken, any free port is used instead: the window
/// only ever opens the address this service actually bound.
pub const PREFERRED_PORT: u16 = 47_820;

pub struct Options {
    /// Folder for the service's settings file.
    pub config_dir: PathBuf,
    /// Library folder offered on first run.
    pub default_library: PathBuf,
}

impl Options {
    /// Per-user defaults (GDD 5.5): settings in `%LOCALAPPDATA%\Laniakea`,
    /// library offered in `%LOCALAPPDATA%\Laniakea\Library`.
    pub fn for_current_user() -> Options {
        let mut base =
            std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(".")).join("Laniakea");
        // Development builds can run against a throwaway home, to try a clean first run without touching
        // the real settings: `$env:LANIAKEA_HOME = 'C:\temp\lk-test'`. Release builds ignore it.
        if cfg!(debug_assertions)
            && let Some(home) = std::env::var_os("LANIAKEA_HOME")
        {
            // CMD's `set A=B && cmd` keeps the space before `&&` in the value, and a Windows folder name
            // cannot end in a space.
            base = PathBuf::from(home.to_string_lossy().trim());
        }
        Options { config_dir: base.join("service"), default_library: base.join("Library") }
    }
}

pub struct Running {
    pub addr: SocketAddr,
    /// Open `launch_url` once in the desktop window to start its session.
    pub launch_url: String,
    /// To be told when the computer is left, so the protected zones lock.
    pub auto_lock: AutoLock,
    state: state::Shared,
}

impl Running {
    /// Calls off the tasks that can still be, for the end of a program that waits for them: a paused one would never end.
    pub fn cancel_jobs(&self) {
        self.state.jobs.cancel_all();
    }
}

/// For the start of a program that runs the service, which has the keys of the open indexes and what it shows of the
/// protected zones: no crash dump of it is written, and SQLCipher can keep those keys out of the paging file.
pub fn keep_memory_off_disk() {
    laniakea_guardian::memory::no_dumps();
    laniakea_guardian::memory::allow_locks();
}

async fn bind() -> io::Result<TcpListener> {
    match TcpListener::bind((Ipv4Addr::LOCALHOST, PREFERRED_PORT)).await {
        Ok(listener) => Ok(listener),
        Err(_) => TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await,
    }
}

/// Binds and serves in the background. It returns at once, so the window can show its start screen, while the configured
/// library (if any) opens behind: with a big one, or one to migrate, that takes a while. The API waits for it.
pub async fn start(options: Options) -> io::Result<Running> {
    let listener = bind().await?;
    let addr = listener.local_addr()?;
    let config_path = options.config_dir.join("config.json");
    let token = secret();

    let state = Arc::new(State::new(addr, config_path.clone(), options.default_library, token.clone()));

    // A library that fails to open (moved drive, newer format) leaves the
    // service running without one; the UI then asks where it is.
    let opening = state.clone();
    tokio::spawn(async move {
        if let Some(root) = Config::load(&config_path).library {
            // One that is gone is not opened: that would make an empty one in its place.
            let open = move || laniakea_core::Layout::exists(&root).then(|| laniakea_core::Library::open(&root));
            if let Ok(Some(Ok(library))) = tokio::task::spawn_blocking(open).await {
                opening.set_library(library);
            }
        }
        opening.set_ready();
    });

    let auto_lock = AutoLock::new(state.clone());
    auto_lock.watch_idle();
    auto_lock.watch_guardian();
    let api = api::routes().route_layer(from_fn_with_state(state.clone(), guard::api));
    let app = Router::new()
        .route("/launch", get(guard::launch))
        .nest("/api", api)
        .fallback(assets::serve)
        .layer(from_fn_with_state(state.clone(), guard::outer))
        .with_state(state.clone());

    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Ok(Running { addr, launch_url: format!("http://{addr}/launch?token={token}"), auto_lock, state })
}
