//! The library itself: which one is open, making the first one, scanning it, and its settings.

use std::path::PathBuf;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use laniakea_core::{Library, ZoneKind};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{ApiError, ApiResult, blocking};
use crate::config::library_location;
use crate::state::Shared;

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/status", get(status))
        .route("/library", post(choose_library))
        .route("/setup/check", post(setup_check))
        .route("/setup", post(setup_library))
        .route("/scan", post(scan))
        .route("/delete-policy", post(set_delete_policy))
}

async fn status(State(state): State<Shared>) -> Json<Value> {
    let current = state.library().map(|l| l.root().to_owned());
    let config = crate::config::Config::load(&state.config_path);
    // One that is not where it was: it moved, or its drive is not connected.
    let is_library = |root: &PathBuf| !state.portable || crate::protected::is_set_up(&laniakea_core::Layout::new(root));
    let lost = if current.is_none() { state.configured_library().filter(is_library) } else { None };
    Json(json!({
        "library": current,
        "lost": lost,
        "setUp": state.is_set_up(),
        "defaultLibrary": state.default_library,
        "portable": state.portable,
        "format": laniakea_core::FORMAT,
        "masterUnlocksSingle": state.master_unlocks_single.load(std::sync::atomic::Ordering::Relaxed),
        "permanentDelete": config.permanent_delete,
        "tagSync": config.tag_sync,
    }))
}

#[derive(Deserialize)]
struct ChooseLibrary {
    path: PathBuf,
}

/// The portable program only has the library beside it.
fn require_own(state: &Shared, root: &std::path::Path) -> ApiResult<()> {
    if state.may_use(root) { Ok(()) } else { Err(ApiError(StatusCode::CONFLICT, "portable_library")) }
}

/// Switches to a library that already exists in the chosen folder (or its `Laniakea` subfolder) and
/// remembers it. A new library is made by the first-run setup, with its master password; this never
/// makes one, so a folder cannot end up as a library nobody can unlock. The wizard uses it too, for a library
/// that moved or that came from another computer.
async fn choose_library(State(state): State<Shared>, Json(body): Json<ChooseLibrary>) -> ApiResult<Json<Value>> {
    // Not while the wizard is making one, which would end up open in its place.
    if state.setup_busy.load(std::sync::atomic::Ordering::SeqCst) {
        return Err(ApiError(StatusCode::CONFLICT, "setup_busy"));
    }
    let (config_path, own) = (state.config_path.clone(), state.clone());
    let opened = tokio::task::spawn_blocking(move || {
        let root = library_location(&body.path).map_err(|err| match err.kind() {
            std::io::ErrorKind::InvalidInput => ApiError(StatusCode::BAD_REQUEST, "invalid_path"),
            _ => ApiError(StatusCode::CONFLICT, "not_a_library"),
        })?;
        require_own(&own, &root)?;
        if !crate::protected::is_set_up(&laniakea_core::Layout::new(&root)) {
            return Err(ApiError(StatusCode::CONFLICT, "not_a_library"));
        }
        let library = Library::open(&root)?;
        let mut config = crate::config::Config::load(&config_path);
        config.library = Some(root);
        config.save(&config_path).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "config"))?;
        Ok::<_, ApiError>(library)
    })
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "panic"))??;
    let root = opened.root().to_owned();
    // Only now, with the new library open: a wrong folder leaves the current one, and its open zones, as they were.
    tokio::task::spawn_blocking(move || crate::protected::switch_library(&state, opened))
        .await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "panic"))?;
    Ok(Json(json!({ "library": root })))
}

#[derive(Deserialize)]
struct SetupCheckBody {
    path: PathBuf,
}

/// The answer to a failed setup call: one short code, no path content, no secret.
fn setup_error(failure: crate::setup::Failure) -> ApiError {
    use crate::setup::Failure::*;
    match failure {
        InvalidPath => ApiError(StatusCode::BAD_REQUEST, "invalid_path"),
        InvalidPassword => ApiError(StatusCode::BAD_REQUEST, "invalid_password"),
        NotEmpty => ApiError(StatusCode::CONFLICT, "folder_not_empty"),
        NotWritable => ApiError(StatusCode::CONFLICT, "folder_not_writable"),
        NoSpace => ApiError(StatusCode::CONFLICT, "folder_no_space"),
        AlreadySetUp => ApiError(StatusCode::CONFLICT, "already_set_up"),
        Failed => ApiError(StatusCode::INTERNAL_SERVER_ERROR, "setup_failed"),
    }
}

/// Setup only exists until it is done: once the library has its master password, these calls are refused.
fn require_first_run(state: &Shared) -> ApiResult<()> {
    if state.is_set_up() {
        return Err(ApiError(StatusCode::CONFLICT, "already_set_up"));
    }
    Ok(())
}

/// Looks at a folder the wizard may use (empty, writable, enough space). Changes nothing.
async fn setup_check(State(state): State<Shared>, Json(body): Json<SetupCheckBody>) -> ApiResult<Json<Value>> {
    require_first_run(&state)?;
    require_own(&state, &body.path)?;
    let check = tokio::task::spawn_blocking(move || crate::setup::check_folder(&body.path))
        .await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "panic"))?
        .map_err(setup_error)?;
    Ok(Json(json!(check)))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetupBody {
    path: PathBuf,
    master_password: String,
    #[serde(default)]
    private_password: Option<String>,
    #[serde(default)]
    hidden_password: Option<String>,
    master_unlocks_single: bool,
}

/// Creates the library in the chosen folder with its master password and both protected zones.
async fn setup_library(State(state): State<Shared>, Json(body): Json<SetupBody>) -> ApiResult<Json<Value>> {
    require_first_run(&state)?;
    require_own(&state, &body.path)?;
    // One setup at a time: a second call while one runs would race it for the same folder.
    if state.setup_busy.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Err(ApiError(StatusCode::CONFLICT, "setup_busy"));
    }
    let request = crate::setup::Request {
        path: body.path,
        master_password: zeroize::Zeroizing::new(body.master_password.into_bytes()),
        private_password: body.private_password.map(|p| zeroize::Zeroizing::new(p.into_bytes())),
        hidden_password: body.hidden_password.map(|p| zeroize::Zeroizing::new(p.into_bytes())),
        master_unlocks_single: body.master_unlocks_single,
    };
    let worker = state.clone();
    let made =
        tokio::task::spawn_blocking(move || crate::setup::create_library(&worker.guardian, &request, &worker.config_path, crate::protected::DEFAULT_KDF)).await;
    state.setup_busy.store(false, std::sync::atomic::Ordering::SeqCst);
    let library = made.map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "panic"))?.map_err(setup_error)?;
    let root = library.root().to_owned();
    state.master_unlocks_single.store(body.master_unlocks_single, std::sync::atomic::Ordering::Relaxed);
    state.set_library(library);
    Ok(Json(json!({ "library": root })))
}

async fn scan(State(state): State<Shared>) -> ApiResult<Json<Value>> {
    let report = blocking(&state, |l| l.scan()).await?;
    Ok(Json(json!(report)))
}

#[derive(Deserialize)]
struct DeletePolicyBody {
    zone: ZoneKind,
    on: bool,
}

/// Sets whether what is deleted in a zone skips the trash. Saved in the service's settings.
async fn set_delete_policy(State(state): State<Shared>, Json(body): Json<DeletePolicyBody>) -> ApiResult<Json<Value>> {
    let path = state.config_path.clone();
    let mut config = crate::config::Config::load(&path);
    config.permanent_delete.set(body.zone, body.on);
    config.save(&path).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "config"))?;
    Ok(Json(json!(config.permanent_delete)))
}
