//! Tags: listing, giving, renaming, colours, zones, and renames a zone has not followed yet.

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use laniakea_core::ZoneKind;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{ApiError, ApiResult, allowed, blocking, folder_zone, open_zones_of};
use crate::state::Shared;

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/tags", get(tags).post(create_tag))
        .route("/tags/all", get(all_tags))
        .route("/tags/orphans", get(orphan_tags))
        .route("/tags/assign", post(assign_tags))
        .route("/tags/remove", post(remove_tag))
        .route("/tags/of", post(tags_of))
        .route("/tags/holders", post(tag_holders))
        .route("/tags/rename", post(rename_tag))
        .route("/tags/delete", post(delete_tag))
        .route("/tags/keep", post(keep_tag))
        .route("/tags/color", post(color_tag))
        .route("/tags/zone", post(zone_tag))
        .route("/tags/similar", post(similar_tags))
        .route("/tags/sync-mode", post(set_tag_sync))
        .route("/tags/pending", get(pending_tag_renames))
        .route("/tags/pending/resolve", post(resolve_tag_rename))
}

#[derive(Deserialize)]
struct FolderParam {
    folder: String,
}

async fn tags(State(state): State<Shared>, headers: HeaderMap, Query(q): Query<FolderParam>) -> ApiResult<Json<Value>> {
    folder_zone(&state, &headers, &q.folder)?;
    let zones = open_zones_of(&state, &headers);
    Ok(Json(json!(blocking(&state, move |l| l.list_tags_across(&q.folder, &zones)).await?)))
}

async fn all_tags(State(state): State<Shared>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let zones = open_zones_of(&state, &headers);
    Ok(Json(json!(blocking(&state, move |l| l.list_all_tags_across(&zones)).await?)))
}

async fn orphan_tags(State(state): State<Shared>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let zones = open_zones_of(&state, &headers);
    Ok(Json(json!(blocking(&state, move |l| l.orphan_tags_across(&zones)).await?)))
}

#[derive(Deserialize)]
struct NameBody {
    name: String,
}

async fn create_tag(State(state): State<Shared>, Json(body): Json<NameBody>) -> ApiResult<Json<Value>> {
    Ok(Json(json!(blocking(&state, move |l| l.create_tag(&body.name)).await?)))
}

#[derive(Deserialize)]
struct AssignBody {
    ids: Vec<String>,
    tags: Vec<String>,
}

async fn assign_tags(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<AssignBody>) -> ApiResult<Json<Value>> {
    let zones = open_zones_of(&state, &headers);
    let tagged = blocking(&state, move |l| l.tag_items_across(&body.ids, &body.tags, &zones)).await?;
    Ok(Json(json!({ "tagged": tagged })))
}

#[derive(Deserialize)]
struct IdsBody {
    ids: Vec<String>,
}

/// For a bulk tag panel: how many of the chosen items carry each tag. Items of a zone this session has not
/// opened are not counted, and their tags are not read.
async fn tags_of(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<IdsBody>) -> ApiResult<Json<Value>> {
    let zones = open_zones_of(&state, &headers);
    let (total, counts) = blocking(&state, move |l| l.tag_counts_across(&body.ids, &zones)).await?;
    let tags: Vec<Value> = counts.into_iter().map(|(name, count)| json!({ "name": name, "count": count })).collect();
    Ok(Json(json!({ "total": total, "tags": tags })))
}

#[derive(Deserialize)]
struct HoldersBody {
    ids: Vec<String>,
    tag: String,
    has: bool,
}

/// Which of the chosen items carry a tag (or lack it), so a bulk change can be undone exactly.
async fn tag_holders(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<HoldersBody>) -> ApiResult<Json<Value>> {
    let zones = open_zones_of(&state, &headers);
    let ids = blocking(&state, move |l| l.items_with_tag_across(&body.ids, &body.tag, body.has, &zones)).await?;
    Ok(Json(json!({ "ids": ids })))
}

#[derive(Deserialize)]
struct RemoveBody {
    ids: Vec<String>,
    tag: String,
}

/// Replies with the tags that have no files left, for the "keep it?" question.
async fn remove_tag(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<RemoveBody>) -> ApiResult<Json<Value>> {
    let zones = open_zones_of(&state, &headers);
    let orphans = blocking(&state, move |l| l.untag_items_across(&body.ids, &body.tag, &zones)).await?;
    Ok(Json(json!({ "orphans": orphans })))
}

#[derive(Deserialize)]
struct RenameBody {
    old: String,
    new: String,
}

async fn rename_tag(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<RenameBody>) -> ApiResult<Json<Value>> {
    let zones = open_zones_of(&state, &headers);
    Ok(Json(json!(blocking(&state, move |l| l.rename_tag_across(&body.old, &body.new, &zones)).await?)))
}

async fn delete_tag(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<NameBody>) -> ApiResult<Json<Value>> {
    let zones = open_zones_of(&state, &headers);
    blocking(&state, move |l| l.delete_tag_across(&body.name, &zones)).await?;
    Ok(Json(json!({})))
}

async fn keep_tag(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<NameBody>) -> ApiResult<Json<Value>> {
    let zones = open_zones_of(&state, &headers);
    blocking(&state, move |l| l.keep_tag_across(&body.name, &zones)).await?;
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
struct ColorBody {
    name: String,
    color: Option<String>,
}

async fn color_tag(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<ColorBody>) -> ApiResult<Json<Value>> {
    let zones = open_zones_of(&state, &headers);
    blocking(&state, move |l| l.set_tag_color_across(&body.name, body.color.as_deref(), &zones)).await?;
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
struct ZoneTagBody {
    name: String,
    zone: ZoneKind,
    present: bool,
}

/// Sends a tag to a zone, or takes it out. Only Public and the zones this session has open can be named.
async fn zone_tag(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<ZoneTagBody>) -> ApiResult<Json<Value>> {
    let zones = open_zones_of(&state, &headers);
    blocking(&state, move |l| l.set_tag_zone_across(&body.name, body.zone, body.present, &zones)).await?;
    Ok(Json(json!({})))
}

async fn similar_tags(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<NameBody>) -> ApiResult<Json<Value>> {
    let zones = open_zones_of(&state, &headers);
    Ok(Json(json!(blocking(&state, move |l| l.similar_tags_across(&body.name, &zones)).await?)))
}

#[derive(Deserialize)]
struct TagSyncBody {
    mode: crate::config::TagSync,
}

/// Chooses between following renames by itself on unlock and asking about each one.
async fn set_tag_sync(State(state): State<Shared>, Json(body): Json<TagSyncBody>) -> ApiResult<Json<Value>> {
    let path = state.config_path.clone();
    let mut config = crate::config::Config::load(&path);
    config.tag_sync = body.mode;
    config.save(&path).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "config"))?;
    Ok(Json(json!(config.tag_sync)))
}

/// Renames an open zone has not followed yet. Only zones this session has open are looked at.
async fn pending_tag_renames(State(state): State<Shared>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let zones = open_zones_of(&state, &headers);
    Ok(Json(json!(blocking(&state, move |l| Ok(l.pending_tag_renames_across(&zones))).await?)))
}

#[derive(Deserialize)]
struct ResolveBody {
    zone: ZoneKind,
    id: String,
    /// Follow the rename (join the tags) or keep the tags apart.
    join: bool,
}

async fn resolve_tag_rename(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<ResolveBody>) -> ApiResult<Json<Value>> {
    allowed(&state, &headers, body.zone)?;
    let zones = open_zones_of(&state, &headers);
    blocking(&state, move |l| l.settle_tag_rename(body.zone, &body.id, body.join, &zones)).await?;
    Ok(Json(json!({})))
}
