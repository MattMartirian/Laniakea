//! Backup and restore. A wrong password answers like a wrong unlock does: `ok: false`, after the same wait.

use std::path::PathBuf;
use std::time::Instant;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use laniakea_core::BackupParts;
use serde::Deserialize;
use serde_json::{Value, json};
use zeroize::Zeroizing;

use super::zones::UNLOCK_TIME;
use super::{ApiError, ApiResult};
use crate::backup::{self, Problem};
use crate::state::Shared;

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/backup", get(progress).post(create))
        .route("/backup/cancel", post(cancel))
        .route("/backup/dismiss", post(dismiss))
        .route("/backup/inspect", post(inspect))
        .route("/backup/restore", post(restore))
}

/// Runs something that asks for a password.
async fn asking<T: Send + 'static>(work: impl FnOnce() -> Result<T, Problem> + Send + 'static) -> ApiResult<Option<T>> {
    let started = Instant::now();
    let done = tokio::task::spawn_blocking(work).await.map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "panic"))?;
    tokio::time::sleep(UNLOCK_TIME.saturating_sub(started.elapsed())).await;
    match done {
        Ok(done) => Ok(Some(done)),
        Err(Problem::WrongPassword) => Ok(None),
        Err(problem) => Err(ApiError(StatusCode::CONFLICT, problem.code())),
    }
}

#[derive(Deserialize)]
struct CreateBody {
    path: PathBuf,
    password: String,
    parts: BackupParts,
    /// The window's own settings, kept as they come.
    #[serde(default)]
    window: String,
}

async fn create(State(state): State<Shared>, Json(body): Json<CreateBody>) -> ApiResult<Json<Value>> {
    let request = backup::Create { path: body.path, password: Zeroizing::new(body.password.into_bytes()), parts: body.parts, window: body.window };
    let started = asking(move || backup::create(&state, request)).await?;
    Ok(Json(json!({ "ok": started.is_some() })))
}

#[derive(Deserialize)]
struct InspectBody {
    path: PathBuf,
    password: String,
}

/// What a backup holds, before deciding to restore it.
async fn inspect(State(state): State<Shared>, Json(body): Json<InspectBody>) -> ApiResult<Json<Value>> {
    let password = Zeroizing::new(body.password.into_bytes());
    let info = asking(move || backup::inspect(&state, &body.path, &password)).await?;
    Ok(Json(json!({ "ok": info.is_some(), "info": info })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RestoreBody {
    path: PathBuf,
    password: String,
    #[serde(default)]
    into: backup::Into,
    folder: Option<PathBuf>,
    /// The master password of the current library, when it is not the one of the backup.
    current_password: Option<String>,
}

async fn restore(State(state): State<Shared>, Json(body): Json<RestoreBody>) -> ApiResult<Json<Value>> {
    let secret = |text: String| Zeroizing::new(text.into_bytes());
    let request =
        backup::Restore { path: body.path, password: secret(body.password), into: body.into, folder: body.folder, current: body.current_password.map(secret) };
    let started = asking(move || backup::restore(&state, request)).await?;
    Ok(Json(json!({ "ok": started.is_some() })))
}

/// The one under way, or how the last one ended until it is dismissed.
async fn progress(State(state): State<Shared>) -> Json<Value> {
    Json(json!(state.backup.view()))
}

async fn cancel(State(state): State<Shared>) -> Json<Value> {
    state.backup.cancel();
    Json(json!({}))
}

async fn dismiss(State(state): State<Shared>) -> Json<Value> {
    state.backup.dismiss();
    Json(json!({}))
}
