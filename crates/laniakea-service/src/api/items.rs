//! Items: listing, order and titles.

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::post;
use axum::{Json, Router};
use laniakea_core::{ItemQuery, ZoneKind};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{ApiResult, allowed, blocking, folder_zone, library, open_zones_of};
use crate::state::Shared;

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/items/list", post(list_items))
        .route("/items/ids", post(list_ids))
        .route("/items/shapes", post(list_shapes))
        .route("/items/reorder", post(reorder_items))
        .route("/items/{id}/title", post(set_item_title))
}

#[derive(Deserialize)]
struct ListBody {
    query: ItemQuery,
    #[serde(default)]
    offset: u64,
    #[serde(default = "default_limit")]
    limit: u64,
}

fn default_limit() -> u64 {
    100
}

async fn list_items(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<ListBody>) -> ApiResult<Json<Value>> {
    folder_zone(&state, &headers, &body.query.folder_id)?;
    let zones = open_zones_of(&state, &headers);
    let page = blocking(&state, move |l| l.list_items_across(&body.query, &zones, body.offset, body.limit)).await?;
    Ok(Json(json!(page)))
}

#[derive(Deserialize)]
struct QueryBody {
    query: ItemQuery,
}

async fn list_ids(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<QueryBody>) -> ApiResult<Json<Value>> {
    folder_zone(&state, &headers, &body.query.folder_id)?;
    let zones = open_zones_of(&state, &headers);
    Ok(Json(json!(blocking(&state, move |l| l.list_item_ids_across(&body.query, &zones)).await?)))
}

async fn list_shapes(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<QueryBody>) -> ApiResult<Json<Value>> {
    folder_zone(&state, &headers, &body.query.folder_id)?;
    let zones = open_zones_of(&state, &headers);
    Ok(Json(json!(blocking(&state, move |l| l.list_shapes_across(&body.query, &zones)).await?)))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReorderBody {
    folder_id: String,
    ids: Vec<String>,
    before: Option<String>,
}

async fn reorder_items(State(state): State<Shared>, Json(body): Json<ReorderBody>) -> ApiResult<Json<Value>> {
    blocking(&state, move |l| l.reorder_items(&body.folder_id, &body.ids, body.before.as_deref())).await?;
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
struct TitleBody {
    title: String,
}

async fn set_item_title(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>, Json(body): Json<TitleBody>) -> ApiResult<Json<Value>> {
    let zone = allowed(&state, &headers, library(&state)?.zone_of_item(&id))?;
    let title = blocking(&state, move |l| match zone {
        ZoneKind::Public => l.set_item_title(&id, &body.title),
        zone => l.set_zone_item_title(zone, &id, &body.title),
    })
    .await?;
    Ok(Json(json!({ "title": title })))
}
