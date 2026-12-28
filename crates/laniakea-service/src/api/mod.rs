//! JSON API under `/api`. Mirrors `ui/src/lib/api/types.ts`. Every library
//! call is blocking, so it runs on Tokio's blocking pool. Each file here
//! answers for one part of the library; what they share is below.

mod backup;
mod files;
mod folders;
mod items;
mod jobs;
mod library;
mod moves;
mod playback;
mod tags;
mod trash;
mod vaults;
mod zones;

use std::sync::Arc;

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use laniakea_core::{Error, Library, VaultId, ZoneKind};
use serde_json::json;

use crate::guard::session_of;
use crate::state::Shared;

pub fn routes() -> Router<Shared> {
    Router::new()
        .merge(backup::routes())
        .merge(files::routes())
        .merge(folders::routes())
        .merge(items::routes())
        .merge(jobs::routes())
        .merge(library::routes())
        .merge(moves::routes())
        .merge(playback::routes())
        .merge(tags::routes())
        .merge(trash::routes())
        .merge(vaults::routes())
        .merge(zones::routes())
}

pub struct ApiError(StatusCode, &'static str);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

impl From<Error> for ApiError {
    fn from(err: Error) -> Self {
        let status = match err {
            Error::NotFound => StatusCode::NOT_FOUND,
            Error::InvalidName | Error::Unsupported | Error::InvalidRequest => StatusCode::BAD_REQUEST,
            Error::NameTaken | Error::FormatTooNew | Error::NoSpace | Error::TrashNotEmpty => StatusCode::CONFLICT,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        ApiError(status, code_of(&err))
    }
}

/// The word the app knows an error by.
fn code_of(err: &Error) -> &'static str {
    match err {
        Error::NotFound => "not_found",
        Error::InvalidName => "invalid_name",
        Error::NameTaken => "name_taken",
        Error::Unsupported => "unsupported",
        Error::InvalidRequest => "invalid_request",
        Error::FormatTooNew => "format_too_new",
        Error::VerifyFailed => "verify_failed",
        Error::Io(_) => "io",
        Error::Database => "database",
        Error::Image => "image",
        Error::WorkerUnavailable => "worker_unavailable",
        Error::NotProcessable => "not_processable",
        Error::HeaderDamaged => "header_damaged",
        Error::Locked => "locked",
        Error::NoSpace => "no_space",
        Error::Cancelled => "cancelled",
        Error::TrashNotEmpty => "trash_not_empty",
    }
}

type ApiResult<T> = Result<T, ApiError>;

fn library(state: &Shared) -> ApiResult<Arc<Library>> {
    state.library().ok_or(ApiError(StatusCode::CONFLICT, "no_library"))
}

/// Runs a blocking library call off the async threads.
async fn blocking<T: Send + 'static>(state: &Shared, work: impl FnOnce(&Library) -> laniakea_core::Result<T> + Send + 'static) -> ApiResult<T> {
    let library = library(state)?;
    tokio::task::spawn_blocking(move || work(&library)).await.map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "panic"))?.map_err(ApiError::from)
}

/// The request's session id; the guard already checked it exists.
fn session(headers: &HeaderMap) -> String {
    session_of(headers).unwrap_or_default().to_owned()
}

/// The zone a folder is in, if this session may use it. A zone that is closed, or open only in another
/// window, answers like a folder that does not exist.
fn folder_zone(state: &Shared, headers: &HeaderMap, folder: &str) -> ApiResult<ZoneKind> {
    let zone = library(state)?.zone_of_folder(folder);
    allowed(state, headers, zone)
}

fn allowed(state: &Shared, headers: &HeaderMap, zone: ZoneKind) -> ApiResult<ZoneKind> {
    if zone == ZoneKind::Public || state.open_zones.is_open(&session(headers), zone) { Ok(zone) } else { Err(ApiError(StatusCode::NOT_FOUND, "not_found")) }
}

/// The protected zones and the folders with a password of their own this session has open.
fn open_zones_of(state: &Shared, headers: &HeaderMap) -> Vec<ZoneKind> {
    state.open_zones.of(&session(headers))
}

/// What a folder with a password of its own is, if this is one.
fn vault_of(library: &Library, folder: &str) -> Option<VaultId> {
    VaultId::parse(folder).filter(|id| library.zone_of_folder(folder) == ZoneKind::Vault(*id))
}

/// The zone the window is told that a job belongs to. What is in a folder with a password is as protected in Public as
/// anywhere, so there it is not Public.
fn told_zone(library: &Library, zone: ZoneKind) -> ZoneKind {
    match library.shown_zone(zone) {
        ZoneKind::Public if zone != ZoneKind::Public => ZoneKind::Private,
        shown => shown,
    }
}

/// Refuses an item this session may not use, like one that is not there.
fn own_item(state: &Shared, headers: &HeaderMap, id: &str) -> ApiResult<()> {
    allowed(state, headers, library(state)?.zone_of_item(id)).map(drop)
}
