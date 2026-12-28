//! The trash of each zone, with that of the folders with a password this session has open in it.

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use laniakea_core::ZoneKind;
use serde::Deserialize;
use serde_json::{Value, json};

use super::files::send_bytes;
use super::{ApiError, ApiResult, allowed, blocking, open_zones_of};
use crate::state::Shared;

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/trash", get(trash_list))
        .route("/trash/thumb", get(trash_thumb))
        .route("/trash/restore", post(trash_restore))
        .route("/trash/purge", post(trash_purge))
        .route("/trash/empty", post(trash_empty))
}

#[derive(Deserialize)]
struct TrashParam {
    zone: ZoneKind,
    id: Option<String>,
}

#[derive(Deserialize)]
struct TrashBody {
    zone: ZoneKind,
    #[serde(default)]
    id: String,
}

/// What a zone's trash holds. A protected zone's trash is only reachable while this session has it open.
async fn trash_list(State(state): State<Shared>, headers: HeaderMap, Query(q): Query<TrashParam>) -> ApiResult<Json<Value>> {
    let zone = allowed(&state, &headers, q.zone)?;
    let open = open_zones_of(&state, &headers);
    let entries = blocking(&state, move |l| l.list_trash_across(zone, &open)).await?;
    Ok(Json(json!(entries)))
}

async fn trash_thumb(State(state): State<Shared>, headers: HeaderMap, Query(q): Query<TrashParam>) -> ApiResult<Response> {
    let _slot = state.thumb_jobs.acquire().await.map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "busy"))?;
    let zone = allowed(&state, &headers, q.zone)?;
    let id = q.id.ok_or(ApiError(StatusCode::BAD_REQUEST, "invalid_request"))?;
    let open = open_zones_of(&state, &headers);
    let sealer = crate::protected::GuardianSealer(state.clone());
    let (bytes, mime) = blocking(&state, move |l| match l.zone_of_trash(zone, &id, &open) {
        ZoneKind::Public => l.trash_thumbnail(&id),
        z => l.zone_trash_thumbnail(z, &id, &sealer),
    })
    .await?;
    Ok(send_bytes(&bytes, mime, &headers))
}

async fn trash_restore(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<TrashBody>) -> ApiResult<Json<Value>> {
    let zone = allowed(&state, &headers, body.zone)?;
    let open = open_zones_of(&state, &headers);
    blocking(&state, move |l| l.restore_trash(l.zone_of_trash(zone, &body.id, &open), &body.id)).await?;
    Ok(Json(json!({ "ok": true })))
}

/// Deletes one entry of a trash for good. This cannot be undone.
async fn trash_purge(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<TrashBody>) -> ApiResult<Json<Value>> {
    let zone = allowed(&state, &headers, body.zone)?;
    let open = open_zones_of(&state, &headers);
    blocking(&state, move |l| l.purge_trash_entry(l.zone_of_trash(zone, &body.id, &open), &body.id)).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn trash_empty(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<TrashBody>) -> ApiResult<Json<Value>> {
    let zone = allowed(&state, &headers, body.zone)?;
    let open = open_zones_of(&state, &headers);
    let purged = blocking(&state, move |l| l.empty_trash_across(zone, &open)).await?;
    Ok(Json(json!({ "purged": purged })))
}
