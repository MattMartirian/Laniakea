//! JSON API under `/api`. Mirrors `ui/src/lib/api/types.ts`. Every library
//! call is blocking, so it runs on Tokio's blocking pool.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use laniakea_core::{Error, ImportMode, ItemQuery, Library, ViewChange, ViewField, ZoneKind};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

use crate::config::library_location;
use crate::guard::session_of;
use crate::jobs::JobKind;
use crate::range::{self, Wanted};
use crate::state::Shared;

/// Every unlock attempt takes this long, right or wrong (OD-16, INV-S6).
const UNLOCK_TIME: Duration = Duration::from_millis(700);

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/status", get(status))
        .route("/library", post(choose_library))
        .route("/setup/check", post(setup_check))
        .route("/setup", post(setup_library))
        .route("/scan", post(scan))
        .route("/tree", get(tree))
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
        .route("/items/list", post(list_items))
        .route("/items/ids", post(list_ids))
        .route("/items/shapes", post(list_shapes))
        .route("/items/move", post(move_items))
        .route("/items/undo-move", post(undo_move))
        .route("/items/reorder", post(reorder_items))
        .route("/folders/slots", post(folder_slots))
        .route("/items/{id}/title", post(set_item_title))
        .route("/items/{id}/video-meta", post(set_video_meta))
        .route("/items/{id}/audio-meta", post(set_audio_meta))
        .route("/items/{id}/resume", get(get_resume).post(set_resume))
        .route("/items/{id}/eq", get(get_eq).post(set_eq))
        .route("/items/{id}/marks", get(list_marks).post(add_mark))
        .route("/items/{id}/marks/{mark}/rename", post(rename_mark))
        .route("/items/{id}/marks/{mark}/delete", post(delete_mark))
        .route("/items/{id}/thumb", post(set_thumbnail).layer(DefaultBodyLimit::max(MAX_FRAME)))
        .route("/items/{id}/thumb/undo", post(restore_thumbnail))
        .route("/items/{id}/thumb", get(thumb))
        .route("/items/{id}/file", get(file))
        .route("/items/{id}/exif", get(exif))
        .route("/items/{id}/audio-info", get(audio_info))
        .route("/items/{id}/preview", get(preview))
        .route("/folders", post(create_folder))
        .route("/folders/{id}/rename", post(rename_folder))
        .route("/views", get(views).post(set_views))
        .route("/jobs", get(jobs))
        .route("/jobs/import", post(import_job))
        .route("/jobs/delete", post(delete_job))
        .route("/delete-policy", post(set_delete_policy))
        .route("/tags/sync-mode", post(set_tag_sync))
        .route("/tags/pending", get(pending_tag_renames))
        .route("/tags/pending/resolve", post(resolve_tag_rename))
        .route("/trash", get(trash_list))
        .route("/trash/thumb", get(trash_thumb))
        .route("/trash/restore", post(trash_restore))
        .route("/trash/purge", post(trash_purge))
        .route("/trash/empty", post(trash_empty))
        .route("/unlock", post(unlock))
        .route("/unlock-all", post(unlock_all))
        .route("/protected/settings", post(set_protected_settings))
        .route("/protected/master-password", post(change_master_password))
        .route("/protected/zone-password", post(change_zone_password))
        .route("/lock", post(lock))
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
            Error::NameTaken | Error::FormatTooNew => StatusCode::CONFLICT,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let code = match err {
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
        };
        ApiError(status, code)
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

async fn status(State(state): State<Shared>) -> Json<Value> {
    let current = state.library().map(|l| l.root().to_owned());
    Json(json!({
        "library": current,
        "setUp": state.is_set_up(),
        "defaultLibrary": state.default_library,
        "format": laniakea_core::FORMAT,
        "masterUnlocksSingle": state.master_unlocks_single.load(std::sync::atomic::Ordering::Relaxed),
        "permanentDelete": crate::config::Config::load(&state.config_path).permanent_delete,
        "tagSync": crate::config::Config::load(&state.config_path).tag_sync,
    }))
}

#[derive(Deserialize)]
struct ChooseLibrary {
    path: PathBuf,
}

/// Switches to a library that already exists in the chosen folder (or its `Laniakea` subfolder) and
/// remembers it. A new library is made by the first-run setup, with its master password; this never
/// makes one, so a folder cannot end up as a library nobody can unlock.
async fn choose_library(State(state): State<Shared>, Json(body): Json<ChooseLibrary>) -> ApiResult<Json<Value>> {
    require_set_up(&state)?;
    let config_path = state.config_path.clone();
    let opened = tokio::task::spawn_blocking(move || {
        let root = library_location(&body.path).map_err(|err| match err.kind() {
            std::io::ErrorKind::InvalidInput => ApiError(StatusCode::BAD_REQUEST, "invalid_path"),
            _ => ApiError(StatusCode::CONFLICT, "not_a_library"),
        })?;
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
    let _gate = state.zone_gate.lock().await;
    let old = state.library();
    let closing = state.clone();
    tokio::task::spawn_blocking(move || crate::protected::close_every_zone(&closing, old.as_deref()))
        .await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "panic"))?;
    state.set_library(opened);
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

/// Switching libraries needs a library that is already set up: before that, the wizard is the way in.
fn require_set_up(state: &Shared) -> ApiResult<()> {
    if !state.is_set_up() {
        return Err(ApiError(StatusCode::CONFLICT, "setup_required"));
    }
    Ok(())
}

/// Looks at a folder the wizard may use (empty, writable, enough space). Changes nothing.
async fn setup_check(State(state): State<Shared>, Json(body): Json<SetupCheckBody>) -> ApiResult<Json<Value>> {
    require_first_run(&state)?;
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

/// The protected zones this session has open: what the root view adds to Public.
fn open_zones_of(state: &Shared, headers: &HeaderMap) -> Vec<ZoneKind> {
    let session = session(headers);
    [ZoneKind::Private, ZoneKind::Hidden].into_iter().filter(|z| state.open_zones.is_open(&session, *z)).collect()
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
struct MoveBody {
    ids: Vec<String>,
    folder_id: String,
}

async fn move_items(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<MoveBody>) -> ApiResult<Json<Value>> {
    let zones = open_zones_of(&state, &headers);
    let sealer = crate::protected::GuardianSealer(state.clone());
    let moved = blocking(&state, move |l| l.move_items_traced(&body.ids, &body.folder_id, &sealer, &zones)).await?;
    Ok(Json(json!({ "moved": moved.len(), "items": moved })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UndoMoveBody {
    /// What the move answered: where each item is now and the folder it came from.
    moves: Vec<UndoStep>,
    /// Tags that move made visible in a zone; they are forgotten there if nothing uses them.
    #[serde(default)]
    new_tags: Vec<UndoTags>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UndoStep {
    id: String,
    folder_id: String,
}

#[derive(Deserialize)]
struct UndoTags {
    zone: ZoneKind,
    names: Vec<String>,
}

/// Takes a move back: each item goes to the folder it came from, then the tags the move had made visible in the
/// target zone are forgotten when no file there uses them. A zone that is locked by now is off limits, as ever.
async fn undo_move(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<UndoMoveBody>) -> ApiResult<Json<Value>> {
    let zones = open_zones_of(&state, &headers);
    for tags in &body.new_tags {
        allowed(&state, &headers, tags.zone)?;
    }
    let sealer = crate::protected::GuardianSealer(state.clone());
    let restored = blocking(&state, move |l| {
        let mut back = 0;
        for step in &body.moves {
            back += l.move_items_across(std::slice::from_ref(&step.id), &step.folder_id, &sealer, &zones)?;
        }
        for tags in &body.new_tags {
            l.forget_new_tags(tags.zone, &tags.names)?;
        }
        Ok(back)
    })
    .await?;
    Ok(Json(json!({ "moved": restored })))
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

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VideoMeta {
    width: u32,
    height: u32,
    duration_ms: u64,
}

/// Videos live in Public only, so a protected zone's answer is the one for an item that is not there.
fn public_item(state: &Shared, headers: &HeaderMap, id: &str) -> ApiResult<()> {
    match allowed(state, headers, library(state)?.zone_of_item(id))? {
        ZoneKind::Public => Ok(()),
        _ => Err(ApiError(StatusCode::NOT_FOUND, "not_found")),
    }
}

/// What the player saw when it opened a video: its real size and length.
async fn set_video_meta(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>, Json(body): Json<VideoMeta>) -> ApiResult<Json<Value>> {
    public_item(&state, &headers, &id)?;
    blocking(&state, move |l| l.set_video_meta(&id, body.width, body.height, body.duration_ms)).await?;
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AudioMeta {
    duration_ms: u64,
}

/// What the player saw when it opened a song: its length.
async fn set_audio_meta(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>, Json(body): Json<AudioMeta>) -> ApiResult<Json<Value>> {
    public_item(&state, &headers, &id)?;
    blocking(&state, move |l| l.set_audio_meta(&id, body.duration_ms)).await?;
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResumeBody {
    following: bool,
    /// Where the file is now; saved only for a followed file.
    at_ms: Option<u64>,
}

/// Whether the user follows this file and where they left it.
async fn get_resume(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    public_item(&state, &headers, &id)?;
    let at = blocking(&state, move |l| l.resume_point(&id)).await?;
    Ok(Json(json!({ "following": at.is_some(), "atMs": at.unwrap_or(0) })))
}

/// Starts or stops following a file, or saves where a followed one stopped.
async fn set_resume(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>, Json(body): Json<ResumeBody>) -> ApiResult<Json<Value>> {
    public_item(&state, &headers, &id)?;
    blocking(&state, move |l| l.set_following(&id, body.following, body.at_ms)).await?;
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
struct EqBody {
    /// The settings object, or null to play the file flat again.
    settings: Option<Value>,
}

/// The equalizer of a video or song: `null` settings when it plays flat.
async fn get_eq(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    public_item(&state, &headers, &id)?;
    let text = blocking(&state, move |l| l.eq_settings(&id)).await?;
    let settings = text.and_then(|t| serde_json::from_str::<Value>(&t).ok());
    Ok(Json(json!({ "settings": settings })))
}

/// Saves or clears the equalizer of a video or song.
async fn set_eq(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>, Json(body): Json<EqBody>) -> ApiResult<Json<Value>> {
    public_item(&state, &headers, &id)?;
    let text = body.settings.map(|v| v.to_string());
    blocking(&state, move |l| l.set_eq_settings(&id, text.as_deref())).await?;
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewMark {
    at_ms: u64,
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
struct MarkName {
    name: String,
}

/// The moments the user flagged in a video.
async fn list_marks(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    public_item(&state, &headers, &id)?;
    let marks = blocking(&state, move |l| l.marks(&id)).await?;
    Ok(Json(json!({ "marks": marks })))
}

async fn add_mark(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>, Json(body): Json<NewMark>) -> ApiResult<Json<Value>> {
    public_item(&state, &headers, &id)?;
    let mark = blocking(&state, move |l| l.add_mark(&id, body.at_ms, &body.name)).await?;
    Ok(Json(json!(mark)))
}

async fn rename_mark(
    State(state): State<Shared>,
    headers: HeaderMap,
    Path((id, mark)): Path<(String, i64)>,
    Json(body): Json<MarkName>,
) -> ApiResult<Json<Value>> {
    public_item(&state, &headers, &id)?;
    blocking(&state, move |l| l.rename_mark(&id, mark, &body.name)).await?;
    Ok(Json(json!({})))
}

async fn delete_mark(State(state): State<Shared>, headers: HeaderMap, Path((id, mark)): Path<(String, i64)>) -> ApiResult<Json<Value>> {
    public_item(&state, &headers, &id)?;
    blocking(&state, move |l| l.delete_mark(&id, mark)).await?;
    Ok(Json(json!({})))
}

/// The most a frame sent as a thumbnail may weigh. The media worker decodes it and draws it again.
const MAX_FRAME: usize = 4 * 1024 * 1024;

async fn set_thumbnail(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>, frame: Bytes) -> ApiResult<Json<Value>> {
    public_item(&state, &headers, &id)?;
    let _slot = state.thumb_jobs.acquire().await.map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "busy"))?;
    blocking(&state, move |l| l.set_item_thumbnail(&id, frame.to_vec())).await?;
    Ok(Json(json!({})))
}

async fn restore_thumbnail(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    public_item(&state, &headers, &id)?;
    blocking(&state, move |l| l.restore_thumbnail(&id)).await?;
    Ok(Json(json!({})))
}

/// The part of a body of `len` bytes that the request asks for.
fn wanted(request: &HeaderMap, len: u64) -> Wanted {
    range::parse(request.get(header::RANGE).and_then(|v| v.to_str().ok()), len)
}

/// 416, with the length the client should have asked within.
fn unsatisfiable(len: u64) -> Response {
    let mut response = StatusCode::RANGE_NOT_SATISFIABLE.into_response();
    response.headers_mut().insert(header::CONTENT_RANGE, format!("bytes */{len}").parse().expect("ascii"));
    response
}

/// Marks a body as seekable, and as a part of it when only a range goes out.
fn describe(response: &mut Response, mime: &'static str, len: u64, part: Option<(u64, u64)>) {
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, mime.parse().expect("static mime"));
    headers.insert(header::ACCEPT_RANGES, "bytes".parse().expect("static value"));
    match part {
        Some((start, end)) => {
            *response.status_mut() = StatusCode::PARTIAL_CONTENT;
            let headers = response.headers_mut();
            headers.insert(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}").parse().expect("ascii"));
            headers.insert(header::CONTENT_LENGTH, (end - start + 1).into());
        }
        None => {
            response.headers_mut().insert(header::CONTENT_LENGTH, len.into());
        }
    }
}

/// Streams a file from disk. Like every answer of the API, it is never cached (`guard::api`).
async fn send_file(path: PathBuf, mime: &'static str, request: &HeaderMap) -> ApiResult<Response> {
    let mut file = tokio::fs::File::open(&path).await.map_err(|_| ApiError(StatusCode::NOT_FOUND, "not_found"))?;
    let len = file.metadata().await.map(|m| m.len()).map_err(|_| ApiError(StatusCode::NOT_FOUND, "not_found"))?;
    let part = match wanted(request, len) {
        Wanted::Unsatisfiable => return Ok(unsatisfiable(len)),
        Wanted::Whole => None,
        Wanted::Part(start, end) => Some((start, end)),
    };
    let mut response = match part {
        None => Body::from_stream(ReaderStream::with_capacity(file, 256 * 1024)).into_response(),
        Some((start, end)) => {
            file.seek(std::io::SeekFrom::Start(start)).await.map_err(|_| ApiError(StatusCode::NOT_FOUND, "not_found"))?;
            Body::from_stream(ReaderStream::with_capacity(file.take(end - start + 1), 256 * 1024)).into_response()
        }
    };
    describe(&mut response, mime, len, part);
    Ok(response)
}

/// Bytes held in memory, such as a decrypted file of a protected zone.
fn send_bytes(bytes: &[u8], mime: &'static str, request: &HeaderMap) -> Response {
    let len = bytes.len() as u64;
    let (body, part) = match wanted(request, len) {
        Wanted::Unsatisfiable => return unsatisfiable(len),
        Wanted::Whole => (bytes.to_vec(), None),
        Wanted::Part(start, end) => (bytes[start as usize..=end as usize].to_vec(), Some((start, end))),
    };
    let mut response = Body::from(body).into_response();
    describe(&mut response, mime, len, part);
    response
}

async fn thumb(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Response> {
    // Bounded: rendering many thumbnails at once would starve the rest.
    let _slot = state.thumb_jobs.acquire().await.map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "busy"))?;
    let zone = allowed(&state, &headers, library(&state)?.zone_of_item(&id))?;
    if zone != ZoneKind::Public {
        let sealer = crate::protected::GuardianSealer(state.clone());
        let (bytes, mime) = blocking(&state, move |l| l.zone_thumbnail(zone, &id, &sealer)).await?;
        return Ok(send_bytes(&bytes, mime, &headers));
    }
    let (path, mime) = blocking(&state, move |l| l.thumbnail(&id)).await?;
    send_file(path, mime, &headers).await
}

async fn file(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Response> {
    let zone = allowed(&state, &headers, library(&state)?.zone_of_item(&id))?;
    if zone != ZoneKind::Public {
        let sealer = crate::protected::GuardianSealer(state.clone());
        let (bytes, mime) = blocking(&state, move |l| l.zone_item_file(zone, &id, &sealer)).await?;
        return Ok(send_bytes(&bytes, mime, &headers));
    }
    let (path, mime) = blocking(&state, move |l| l.item_file(&id)).await?;
    send_file(path, mime, &headers).await
}

/// A picture of an image the browser cannot draw (a TIFF), made by the media worker: a JPEG or PNG that fits 4096 px.
/// Not kept anywhere. It needs the same access as the file.
async fn preview(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Response> {
    let zone = allowed(&state, &headers, library(&state)?.zone_of_item(&id))?;
    let (mime, data) = if zone != ZoneKind::Public {
        let sealer = crate::protected::GuardianSealer(state.clone());
        blocking(&state, move |l| l.zone_item_preview(zone, &id, &sealer)).await?
    } else {
        blocking(&state, move |l| l.item_preview(&id)).await?
    };
    Ok(send_bytes(&data, mime, &headers))
}

/// The camera data and place of a photo, read by the media worker when asked. Never stored, and never sent
/// with the listing: only this answer carries it, and only to the session that may open the item.
async fn exif(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let zone = allowed(&state, &headers, library(&state)?.zone_of_item(&id))?;
    let entries = if zone != ZoneKind::Public {
        let sealer = crate::protected::GuardianSealer(state.clone());
        blocking(&state, move |l| l.zone_item_exif(zone, &id, &sealer)).await?
    } else {
        blocking(&state, move |l| l.item_exif(&id)).await?
    };
    Ok(Json(json!({ "entries": entries })))
}

/// What a song says about itself and how it looks, read by the media worker and kept. Songs live in Public
/// only for now, so a protected zone's answer is the one for an item that is not there.
async fn audio_info(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Json<laniakea_core::AudioInfo>> {
    public_item(&state, &headers, &id)?;
    Ok(Json(blocking(&state, move |l| l.audio_info(&id)).await?))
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

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportBody {
    folder_id: String,
    paths: Vec<PathBuf>,
    mode: ImportMode,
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

/// Running and recently finished jobs.
async fn jobs(State(state): State<Shared>) -> Json<Value> {
    Json(json!(state.jobs.list()))
}

/// Starts importing files picked in the file dialog or dropped on the window.
/// Paths are local, which is fine: only the local desktop window holds a
/// session today. Returns at once with the job id.
async fn import_job(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<ImportBody>) -> ApiResult<Json<Value>> {
    let library = library(&state)?;
    let zone = library.zone_of_folder(&body.folder_id);
    if zone != ZoneKind::Public && !state.open_zones.is_open(&session(&headers), zone) {
        return Err(ApiError(StatusCode::NOT_FOUND, "not_found"));
    }
    let paths: Vec<PathBuf> = body.paths.into_iter().filter(|p| p.is_absolute()).collect();
    let id = state.jobs.add(JobKind::Import, Some(body.folder_id.clone()), zone, paths.len() as u64);
    let (job, jobs) = (id.clone(), state.clone());
    tokio::task::spawn_blocking(move || {
        for path in &paths {
            let imported = match zone {
                ZoneKind::Public => library.import(&body.folder_id, std::slice::from_ref(path), body.mode),
                zone => library.import_to_zone(zone, &body.folder_id, std::slice::from_ref(path), body.mode, &crate::protected::GuardianSealer(jobs.clone())),
            };
            match imported {
                Ok(r) => jobs.jobs.step(&job, r.imported, r.skipped, r.failed),
                Err(_) => jobs.jobs.step(&job, 0, 0, 1),
            }
        }
        jobs.jobs.finish(&job);
    });
    Ok(Json(json!({ "id": id })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeleteBody {
    #[serde(default)]
    item_ids: Vec<String>,
    #[serde(default)]
    folder_ids: Vec<String>,
}

/// Starts sending items and folders to the app trash, or deleting them for good in the zones set to that
/// (the setting is read here, so no layout or selection can get around it). Returns the job id.
async fn delete_job(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<DeleteBody>) -> ApiResult<Json<Value>> {
    let library = library(&state)?;
    let total = (body.item_ids.len() + body.folder_ids.len()) as u64;
    // What lives in a zone this session has not opened is not even counted as failed: it does not exist.
    let open = open_zones_of(&state, &headers);
    let policy = crate::config::Config::load(&state.config_path).permanent_delete;
    let id = state.jobs.add(JobKind::Delete, None, ZoneKind::Public, total);
    let (job, jobs) = (id.clone(), state.clone());
    tokio::task::spawn_blocking(move || {
        let reachable = |zone: ZoneKind| zone == ZoneKind::Public || open.contains(&zone);
        for item in &body.item_ids {
            let zone = library.zone_of_item(item);
            let done = match zone {
                z if !reachable(z) => Err(laniakea_core::Error::NotFound),
                ZoneKind::Public if policy.public => library.delete_item_forever(item),
                ZoneKind::Public => library.delete_item(item),
                z if policy.of(z) => library.delete_zone_item_forever(z, item),
                z => library.delete_zone_item(z, item),
            };
            match done {
                Ok(()) => jobs.jobs.step(&job, 1, 0, 0),
                Err(_) => jobs.jobs.step(&job, 0, 0, 1),
            }
        }
        for folder in &body.folder_ids {
            let zone = library.zone_of_folder(folder);
            let done = match zone {
                z if !reachable(z) => Err(laniakea_core::Error::NotFound),
                ZoneKind::Public if policy.public => library.delete_folder_forever(folder),
                ZoneKind::Public => library.delete_folder(folder),
                z if policy.of(z) => library.delete_zone_folder_forever(z, folder),
                z => library.delete_zone_folder(z, folder),
            };
            match done {
                Ok(_) => jobs.jobs.step(&job, 1, 0, 0),
                Err(_) => jobs.jobs.step(&job, 0, 0, 1),
            }
        }
        jobs.jobs.finish(&job);
    });
    Ok(Json(json!({ "id": id })))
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
    let entries = blocking(&state, move |l| l.list_trash(zone)).await?;
    Ok(Json(json!(entries)))
}

async fn trash_thumb(State(state): State<Shared>, headers: HeaderMap, Query(q): Query<TrashParam>) -> ApiResult<Response> {
    let _slot = state.thumb_jobs.acquire().await.map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "busy"))?;
    let zone = allowed(&state, &headers, q.zone)?;
    let id = q.id.ok_or(ApiError(StatusCode::BAD_REQUEST, "invalid_request"))?;
    let sealer = crate::protected::GuardianSealer(state.clone());
    let (bytes, mime) = blocking(&state, move |l| match zone {
        ZoneKind::Public => l.trash_thumbnail(&id),
        z => l.zone_trash_thumbnail(z, &id, &sealer),
    })
    .await?;
    Ok(send_bytes(&bytes, mime, &headers))
}

async fn trash_restore(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<TrashBody>) -> ApiResult<Json<Value>> {
    let zone = allowed(&state, &headers, body.zone)?;
    blocking(&state, move |l| l.restore_trash(zone, &body.id)).await?;
    Ok(Json(json!({ "ok": true })))
}

/// Deletes one entry of a trash for good. This cannot be undone.
async fn trash_purge(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<TrashBody>) -> ApiResult<Json<Value>> {
    let zone = allowed(&state, &headers, body.zone)?;
    blocking(&state, move |l| l.purge_trash_entry(zone, &body.id)).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn trash_empty(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<TrashBody>) -> ApiResult<Json<Value>> {
    let zone = allowed(&state, &headers, body.zone)?;
    let purged = blocking(&state, move |l| l.empty_trash(zone)).await?;
    Ok(Json(json!({ "purged": purged })))
}

#[derive(Deserialize)]
struct UnlockBody {
    zone: ZoneKind,
    password: String,
}

/// After a zone opens, a tag that was recoloured while it was locked takes the colour of its latest change.
async fn catch_up_tags(state: &Shared, headers: &HeaderMap) {
    let zones = open_zones_of(state, headers);
    let auto = crate::config::Config::load(&state.config_path).tag_sync == crate::config::TagSync::Auto;
    let _ = blocking(state, move |l| {
        l.unify_tag_colors(&zones)?;
        // A tag renamed while this zone was locked follows the rename, unless the user wants to be asked.
        if auto {
            l.follow_tag_renames(&zones);
        }
        Ok(())
    })
    .await;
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

/// Opens a protected zone for this session: the key guardian checks the password against the zone's own
/// password or the master. Every attempt takes at least the same time, right or wrong, and every failure
/// answers the same (OD-16, INV-S6).
async fn unlock(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<UnlockBody>) -> Json<Value> {
    let started = std::time::Instant::now();
    let session = session(&headers);
    let gate = state.zone_gate.lock().await;
    let root = state.library().map(|l| l.root().to_owned());
    let password = zeroize::Zeroizing::new(body.password.into_bytes());
    let zone = body.zone;
    let worker = state.clone();
    let library = state.library();
    let opened = tokio::task::spawn_blocking(move || {
        let layout = laniakea_core::Layout::new(root?);
        let allowed = worker.master_unlocks_single.load(std::sync::atomic::Ordering::Relaxed);
        let id = crate::protected::unlock_zone(&worker.guardian, &layout, zone, &password, allowed).ok()?;
        let library = library?;
        if !crate::protected::open_index(&worker.guardian, &library, zone, &id) {
            crate::protected::abandon_unlock(&worker, &library, &[(zone, id)]);
            return None;
        }
        Some(id)
    })
    .await
    .ok()
    .flatten();
    let ok = match opened {
        Some(id) => {
            state.zone_ids.lock().unwrap_or_else(|p| p.into_inner()).insert(zone, id);
            state.open_zones.mark_open(&session, zone);
            catch_up_tags(&state, &headers).await;
            true
        }
        None => false,
    };
    drop(gate);
    tokio::time::sleep(UNLOCK_TIME.saturating_sub(started.elapsed())).await;
    Json(json!({ "ok": ok }))
}

#[derive(Deserialize)]
struct UnlockAllBody {
    password: String,
}

/// "Unlock all": the master password opens every protected zone for this session, same timing and same
/// answer shape as a single unlock.
async fn unlock_all(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<UnlockAllBody>) -> Json<Value> {
    let started = std::time::Instant::now();
    let session = session(&headers);
    let gate = state.zone_gate.lock().await;
    let root = state.library().map(|l| l.root().to_owned());
    let password = zeroize::Zeroizing::new(body.password.into_bytes());
    let worker = state.clone();
    let library = state.library();
    let opened = tokio::task::spawn_blocking(move || {
        let layout = laniakea_core::Layout::new(root?);
        let zones = crate::protected::unlock_all(&worker.guardian, &layout, &password).ok()?;
        let library = library?;
        if !zones.iter().all(|(zone, id)| crate::protected::open_index(&worker.guardian, &library, *zone, id)) {
            crate::protected::abandon_unlock(&worker, &library, &zones);
            return None;
        }
        Some(zones)
    })
    .await
    .ok()
    .flatten();
    let ok = match opened {
        Some(zones) => {
            {
                let mut ids = state.zone_ids.lock().unwrap_or_else(|p| p.into_inner());
                for (zone, id) in zones {
                    ids.insert(zone, id);
                    state.open_zones.mark_open(&session, zone);
                }
            }
            catch_up_tags(&state, &headers).await;
            true
        }
        None => false,
    };
    drop(gate);
    tokio::time::sleep(UNLOCK_TIME.saturating_sub(started.elapsed())).await;
    Json(json!({ "ok": ok }))
}

#[derive(Deserialize)]
struct MasterPasswordBody {
    old: String,
    new: String,
}

/// Changes the master password. A wrong old password and any other failure answer alike, after the same wait.
async fn change_master_password(State(state): State<Shared>, Json(body): Json<MasterPasswordBody>) -> Json<Value> {
    let started = std::time::Instant::now();
    let root = state.library().map(|l| l.root().to_owned());
    let (old, new) = (zeroize::Zeroizing::new(body.old.into_bytes()), zeroize::Zeroizing::new(body.new.into_bytes()));
    let worker = state.clone();
    let ok = tokio::task::spawn_blocking(move || {
        let layout = laniakea_core::Layout::new(root?);
        crate::protected::change_master_password(&worker.guardian, &layout, &old, &new, crate::protected::DEFAULT_KDF).ok()
    })
    .await
    .ok()
    .flatten()
    .is_some();
    tokio::time::sleep(UNLOCK_TIME.saturating_sub(started.elapsed())).await;
    Json(json!({ "ok": ok }))
}

#[derive(Deserialize)]
struct ZonePasswordBody {
    zone: ZoneKind,
    current: String,
    /// The zone's new own password; null takes its own password away.
    new: Option<String>,
}

/// Gives a protected zone its own password, changes it, or takes it away. `current` is the zone's own
/// password or the master password.
async fn change_zone_password(State(state): State<Shared>, Json(body): Json<ZonePasswordBody>) -> ApiResult<Json<Value>> {
    if body.zone == ZoneKind::Public {
        return Err(ApiError(StatusCode::BAD_REQUEST, "invalid_request"));
    }
    let started = std::time::Instant::now();
    let root = state.library().map(|l| l.root().to_owned());
    let current = zeroize::Zeroizing::new(body.current.into_bytes());
    let new = body.new.map(|n| zeroize::Zeroizing::new(n.into_bytes()));
    let (zone, worker) = (body.zone, state.clone());
    let ok = tokio::task::spawn_blocking(move || {
        let layout = laniakea_core::Layout::new(root?);
        crate::protected::change_zone_password(&worker.guardian, &layout, zone, &current, new.as_deref().map(|n| n.as_slice()), crate::protected::DEFAULT_KDF)
            .ok()
    })
    .await
    .ok()
    .flatten()
    .is_some();
    tokio::time::sleep(UNLOCK_TIME.saturating_sub(started.elapsed())).await;
    Ok(Json(json!({ "ok": ok })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProtectedSettings {
    master_unlocks_single: bool,
}

/// Saves whether the master password may also open a single zone.
async fn set_protected_settings(State(state): State<Shared>, Json(body): Json<ProtectedSettings>) -> ApiResult<Json<Value>> {
    let path = state.config_path.clone();
    let mut config = crate::config::Config::load(&path);
    config.master_unlocks_single = body.master_unlocks_single;
    config.save(&path).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "config"))?;
    state.master_unlocks_single.store(body.master_unlocks_single, std::sync::atomic::Ordering::Relaxed);
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
struct LockBody {
    #[serde(default)]
    zone: Option<ZoneKind>,
}

/// Locks one zone, or all of them when no zone is given.
async fn lock(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<LockBody>) -> Json<Value> {
    let _gate = state.zone_gate.lock().await;
    state.open_zones.lock(&session(&headers), body.zone);
    // A key leaves the guardian as soon as no session has its zone open (INV-S10).
    let idle: Vec<(ZoneKind, String)> = {
        let mut ids = state.zone_ids.lock().unwrap_or_else(|p| p.into_inner());
        let gone: Vec<ZoneKind> = ids.keys().copied().filter(|k| !state.open_zones.any_open(*k)).collect();
        gone.into_iter().filter_map(|k| ids.remove(&k).map(|id| (k, id))).collect()
    };
    let worker = state.clone();
    let library = state.library();
    let _ = tokio::task::spawn_blocking(move || {
        for (zone, id) in idle {
            // The index first, then the key: nothing is left to read once the key is gone.
            worker.jobs.forget_zone(zone);
            if let Some(library) = &library {
                library.close_zone(zone);
            }
            let _ = worker.guardian.lock(&id);
        }
    })
    .await;
    Json(json!({}))
}
