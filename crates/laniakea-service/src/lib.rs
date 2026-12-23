//! Laniakea service: the Axum HTTP layer over `laniakea-core` (GDD 6.2).
//!
//! It listens on loopback only. The desktop shell starts it, then opens the
//! single-use launch URL in its window; see `guard` for the access rules.

mod api;
mod assets;
mod config;
mod guard;
mod jobs;
mod protected;
mod range;
mod open_zones;
mod setup;
mod state;

use std::collections::HashSet;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use axum::Router;
use axum::middleware::from_fn_with_state;
use axum::routing::get;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;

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
        let mut base = std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Laniakea");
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
}

async fn bind() -> io::Result<TcpListener> {
    match TcpListener::bind((Ipv4Addr::LOCALHOST, PREFERRED_PORT)).await {
        Ok(listener) => Ok(listener),
        Err(_) => TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await,
    }
}

/// Binds, opens the configured library (if any) and serves in the background.
pub async fn start(options: Options) -> io::Result<Running> {
    let listener = bind().await?;
    let addr = listener.local_addr()?;
    let config_path = options.config_dir.join("config.json");
    let token = secret();
    let jobs = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1).clamp(1, 4));

    let state = Arc::new(State {
        origin: format!("http://{addr}"),
        host: addr.to_string(),
        config_path: config_path.clone(),
        default_library: options.default_library,
        library: RwLock::new(None),
        launch_token: Mutex::new(Some(token.clone())),
        sessions: Mutex::new(HashSet::new()),
        thumb_jobs: Semaphore::new(jobs),
        jobs: Default::default(),
        open_zones: Default::default(),
        guardian: laniakea_guardian::client::GuardianClient::discover(),
        zone_ids: Default::default(),
        master_unlocks_single: std::sync::atomic::AtomicBool::new(Config::load(&config_path).master_unlocks_single),
        setup_busy: std::sync::atomic::AtomicBool::new(false),
    });

    // A library that fails to open (moved drive, newer format) leaves the
    // service running without one; the UI then asks where it is.
    if let Some(root) = Config::load(&config_path).library {
        let opened = tokio::task::spawn_blocking(move || laniakea_core::Library::open(&root)).await;
        if let Ok(Ok(library)) = opened {
            state.set_library(library);
        }
    }

    let api = api::routes().route_layer(from_fn_with_state(state.clone(), guard::api));
    let app = Router::new()
        .route("/launch", get(guard::launch))
        .nest("/api", api)
        .fallback(assets::serve)
        .layer(from_fn_with_state(state.clone(), guard::outer))
        .with_state(state);

    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Ok(Running { addr, launch_url: format!("http://{addr}/launch?token={token}") })
}
