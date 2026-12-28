//! The folder tree and how each folder is shown.

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use laniakea_core::{ViewChange, ViewField, ZoneKind};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{ApiResult, blocking, folder_zone, session};
use crate::state::Shared;

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/tree", get(tree))
        .route("/folders/slots", post(folder_slots))
        .route("/folders", post(create_folder))
        .route("/folders/{id}/rename", post(rename_folder))
        .route("/views", get(views).post(set_views))
}

/// Public, and each protected zone this session has open (Hidden is only ever listed once it is open).
async fn tree(State(state): State<Shared>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let session = session(&headers);
    let open = state.clone();
    let tree = blocking(&state, move |l| {
        let mut tree = l.tree()?;
        for kind in [ZoneKind::Private, ZoneKind::Hidden] {
            if !open.open_zones.is_open(&session, kind) {
                continue;
            }
            let Ok(node) = l.zone_tree(kind) else { continue };
            match tree.iter_mut().find(|n| n.zone == kind) {
                Some(slot) => *slot = node,
                None => tree.push(node),
            }
        }
        Ok(tree)
    })
    .await?;
    Ok(Json(json!(tree)))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SlotsBody {
    view_id: String,
    #[serde(default)]
    deep: bool,
}

/// Where each subfolder sits among the view's items, as the count of items before it.
async fn folder_slots(State(state): State<Shared>, Json(body): Json<SlotsBody>) -> ApiResult<Json<Value>> {
    let slots = blocking(&state, move |l| l.folder_slots(&body.view_id, body.deep)).await?;
    let slots: Vec<Value> = slots.into_iter().map(|(id, slot)| json!({ "id": id, "slot": slot })).collect();
    Ok(Json(json!({ "slots": slots })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateFolder {
    parent_id: String,
    name: String,
}

async fn create_folder(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<CreateFolder>) -> ApiResult<Json<Value>> {
    let session = session(&headers);
    let open = state.clone();
    let id = blocking(&state, move |l| match l.zone_of_folder(&body.parent_id) {
        ZoneKind::Public => l.create_folder(&body.parent_id, &body.name),
        // A zone open for someone else is not open for this session: same answer as a folder that is not there.
        zone if open.open_zones.is_open(&session, zone) => l.create_zone_folder(zone, &body.parent_id, &body.name),
        _ => Err(laniakea_core::Error::NotFound),
    })
    .await?;
    Ok(Json(json!({ "id": id })))
}

#[derive(Deserialize)]
struct Rename {
    name: String,
}

async fn rename_folder(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>, Json(body): Json<Rename>) -> ApiResult<Json<Value>> {
    let zone = folder_zone(&state, &headers, &id)?;
    blocking(&state, move |l| match zone {
        ZoneKind::Public => l.rename_folder(&id, &body.name),
        zone => l.rename_zone_folder(zone, &id, &body.name),
    })
    .await?;
    Ok(Json(json!({})))
}

/// Sort order, view mode and subfolder placement chosen per folder.
async fn views(State(state): State<Shared>) -> ApiResult<Json<Value>> {
    Ok(Json(json!(blocking(&state, |l| l.folder_views()).await?)))
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum FieldBody {
    Sort,
    Mode,
    Folders,
    Subitems,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ViewChangeBody {
    folder_id: String,
    field: FieldBody,
    value: Option<String>,
    #[serde(default)]
    below: bool,
}

#[derive(Deserialize)]
struct ViewsBody {
    changes: Vec<ViewChangeBody>,
}

/// Stores choices for the root and Public folders only; protected zones keep
/// theirs in the window, so the unencrypted index never names their folders.
async fn set_views(State(state): State<Shared>, Json(body): Json<ViewsBody>) -> ApiResult<Json<Value>> {
    let changes: Vec<ViewChange> = body
        .changes
        .into_iter()
        .map(|c| ViewChange {
            folder_id: c.folder_id,
            field: match c.field {
                FieldBody::Sort => ViewField::Sort,
                FieldBody::Mode => ViewField::Mode,
                FieldBody::Folders => ViewField::Folders,
                FieldBody::Subitems => ViewField::Subitems,
            },
            value: c.value,
            below: c.below,
        })
        .collect();
    blocking(&state, move |l| l.set_folder_views(&changes)).await?;
    Ok(Json(json!({})))
}
