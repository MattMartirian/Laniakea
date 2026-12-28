//! Long work that reports its progress: importing, deleting and exporting.

use std::fs;
use std::path::PathBuf;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use laniakea_core::{ImportMode, ZoneKind};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{ApiError, ApiResult, allowed, blocking, library, open_zones_of, session};
use crate::jobs::JobKind;
use crate::state::Shared;

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/jobs", get(jobs))
        .route("/jobs/import", post(import_job))
        .route("/jobs/delete", post(delete_job))
        .route("/jobs/export", post(export_job))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportBody {
    folder_id: String,
    paths: Vec<PathBuf>,
    mode: ImportMode,
}

/// Running and recently finished jobs.
async fn jobs(State(state): State<Shared>) -> Json<Value> {
    Json(json!(state.jobs.list()))
}

/// Starts importing files and whole folders picked in a dialog or dropped on the window. What they hold is listed
/// first, and nothing starts when the drive has no room for it.
/// Paths are local, which is fine: only the local desktop window holds a
/// session today. Returns the job id once the import is under way.
async fn import_job(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<ImportBody>) -> ApiResult<Json<Value>> {
    let zone = allowed(&state, &headers, library(&state)?.zone_of_folder(&body.folder_id))?;
    let paths: Vec<PathBuf> = body.paths.into_iter().filter(|p| p.is_absolute()).collect();
    let library = library(&state)?;
    let plan = blocking(&state, move |l| {
        let plan = l.plan_import(&paths);
        l.check_space(&plan, zone, body.mode)?;
        Ok(plan)
    })
    .await?;
    let id = state.jobs.add(JobKind::Import, Some(body.folder_id.clone()), zone, plan.total());
    let (job, jobs) = (id.clone(), state.clone());
    tokio::task::spawn_blocking(move || {
        let sealer = crate::protected::GuardianSealer(jobs.clone());
        library.import_plan(zone, &body.folder_id, &plan, body.mode, &sealer, &mut |r| jobs.jobs.step(&job, r.imported, r.skipped, r.failed));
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
#[serde(rename_all = "camelCase")]
struct ExportBody {
    item_ids: Vec<String>,
    path: PathBuf,
}

/// Starts writing readable copies of items to a folder outside the library, and returns the job id. The folder is
/// checked first, and nothing starts when its drive has no room.
async fn export_job(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<ExportBody>) -> ApiResult<Json<Value>> {
    let refuse = |code: &'static str| ApiError(StatusCode::BAD_REQUEST, code);
    let library = library(&state)?;
    let (ids, dir, root) = (body.item_ids, body.path, library.root().to_owned());
    if !dir.is_absolute() || !dir.is_dir() {
        return Err(refuse("invalid_path"));
    }
    // A readable copy inside the library would be taken for a new Public file by the next scan.
    match (fs::canonicalize(&dir), fs::canonicalize(root)) {
        (Ok(dir), Ok(root)) if !dir.starts_with(&root) => {}
        (Ok(_), Ok(_)) => return Err(refuse("export_inside_library")),
        _ => return Err(refuse("invalid_path")),
    }
    let open = open_zones_of(&state, &headers);
    let reachable: Vec<String> = ids.iter().filter(|id| matches!(library.zone_of_item(id), z if z == ZoneKind::Public || open.contains(&z))).cloned().collect();
    // The least visible zone of the selection: the job is forgotten when that one locks.
    let zone = reachable.iter().map(|id| library.zone_of_item(id)).fold(ZoneKind::Public, |a, b| if a.is_more_visible_than(b) { b } else { a });
    let needed = blocking(&state, move |l| l.export_size(&reachable)).await?;
    if fs4::available_space(&dir).is_ok_and(|free| free < needed) {
        return Err(ApiError(StatusCode::CONFLICT, "folder_no_space"));
    }
    let id = state.jobs.add(JobKind::Export, None, zone, ids.len() as u64);
    let (job, jobs, session) = (id.clone(), state.clone(), session(&headers));
    tokio::task::spawn_blocking(move || {
        let sealer = crate::protected::GuardianSealer(jobs.clone());
        for item in &ids {
            let zone = library.zone_of_item(item);
            // Asked again for each file: locking the zone stops the export there.
            let usable = zone == ZoneKind::Public || jobs.open_zones.is_open(&session, zone);
            if usable && library.export_item(zone, item, &dir, &sealer).is_ok() {
                jobs.jobs.step(&job, 1, 0, 0);
            } else {
                jobs.jobs.step(&job, 0, 0, 1);
            }
        }
        jobs.jobs.finish(&job);
    });
    Ok(Json(json!({ "id": id })))
}
