//! Long work that reports its progress: importing, deleting and exporting.

use std::fs;
use std::path::PathBuf;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use laniakea_core::{ImportMode, Library, ZoneKind};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{ApiError, ApiResult, allowed, blocking, library, open_zones_of, session};
use crate::jobs::JobKind;
use crate::state::Shared;

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/jobs", get(jobs))
        .route("/jobs/pause", post(pause_job))
        .route("/jobs/resume", post(resume_job))
        .route("/jobs/cancel", post(cancel_job))
        .route("/jobs/import", post(import_job))
        .route("/jobs/import/check", post(check_import))
        .route("/jobs/cut", post(cut_transfers))
        .route("/jobs/delete", post(delete_job))
        .route("/jobs/export", post(export_job))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportBody {
    folder_id: String,
    paths: Vec<PathBuf>,
    mode: ImportMode,
    /// Files that cannot come are left out, instead of calling everything off.
    #[serde(default)]
    leave_out: bool,
}

impl ImportBody {
    fn sources(&self) -> Vec<PathBuf> {
        self.paths.iter().filter(|p| p.is_absolute()).cloned().collect()
    }
}

/// Running and recently finished jobs.
async fn jobs(State(state): State<Shared>) -> Json<Value> {
    Json(json!(state.jobs.list()))
}

#[derive(Deserialize)]
struct JobBody {
    id: String,
}

/// Each of these answers whether it was in time: a job that is ending cannot be stopped any more.
async fn pause_job(State(state): State<Shared>, Json(body): Json<JobBody>) -> Json<Value> {
    let mut paused = state.jobs.pause(&body.id);
    // A backup that has just started would wait for it, with nobody able to open or lock a zone meanwhile.
    if state.backup.holds_files() {
        state.jobs.resume(&body.id);
        paused = false;
    }
    Json(json!({ "ok": paused }))
}

async fn resume_job(State(state): State<Shared>, Json(body): Json<JobBody>) -> Json<Value> {
    Json(json!({ "ok": state.jobs.resume(&body.id) }))
}

async fn cancel_job(State(state): State<Shared>, Json(body): Json<JobBody>) -> Json<Value> {
    Json(json!({ "ok": state.jobs.cancel(&body.id) }))
}

/// How transfers that were cut (the app closed, the power went) ended, each told once.
async fn cut_transfers(State(state): State<Shared>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    Ok(Json(json!(library(&state)?.take_cut_transfers(&open_zones_of(&state, &headers)))))
}

/// The answer about something that has not started: the room it needs, how much is missing, and the files that cannot
/// come. Only the first few are named.
pub(super) fn space_and_blocked(library: &Library, needed: u64, blocked: &[String]) -> Value {
    const NAMED: usize = 20;
    json!({ "needed": needed, "missing": library.space_missing(needed), "blockedCount": blocked.len(), "blocked": &blocked[..blocked.len().min(NAMED)] })
}

/// What an import would take before starting it.
async fn check_import(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<ImportBody>) -> ApiResult<Json<Value>> {
    let zone = allowed(&state, &headers, library(&state)?.zone_of_folder(&body.folder_id))?;
    let checked = blocking(&state, move |l| {
        let plan = l.plan_import(&body.sources());
        let needed = plan.space_needed(zone, body.mode, l.root());
        Ok(space_and_blocked(l, needed, &l.blocked_files(&plan, body.mode)))
    });
    Ok(Json(checked.await?))
}

/// Starts importing files and whole folders picked in a dialog or dropped on the window. What they hold is listed
/// first, and nothing starts when the drive has no room for it. All of it arrives or, when something goes wrong, none.
/// Paths are local, which is fine: only the local desktop window holds a
/// session today. Returns the job id once the import is under way.
async fn import_job(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<ImportBody>) -> ApiResult<Json<Value>> {
    let zone = allowed(&state, &headers, library(&state)?.zone_of_folder(&body.folder_id))?;
    let paths = body.sources();
    let library = library(&state)?;
    let plan = blocking(&state, move |l| {
        let plan = l.plan_import(&paths);
        l.check_space(&plan, zone, body.mode)?;
        Ok(plan)
    })
    .await?;
    let id = state.jobs.add(JobKind::Import, Some(body.folder_id.clone()), zone, plan.total());
    state.jobs.set_bytes(&id, plan.bytes());
    let (job, state) = (id.clone(), state.clone());
    tokio::task::spawn_blocking(move || {
        let sealer = crate::protected::GuardianSealer(state.clone());
        let jobs = &state.jobs;
        let ended = library.import_plan(&body.folder_id, plan, body.mode, body.leave_out, &sealer, &mut jobs.work(&job));
        match ended {
            Ok(kept) => {
                jobs.keep(&job, kept);
                jobs.finish(&job);
            }
            Err(stopped) => jobs.call_off(&job, super::code_of(&stopped.error), stopped.file),
        }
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
        let (items, vaults) = library.part_file_vaults(body.item_ids);
        let work = jobs.jobs.work(&job);
        let mut stopped = false;
        for item in &items {
            if work.check().is_err() {
                stopped = true;
                break;
            }
            let zone = library.zone_of_item(item);
            let done = match zone {
                z if !reachable(z) => Err(laniakea_core::Error::NotFound),
                ZoneKind::Public if policy.public => library.delete_item_forever(item),
                ZoneKind::Public => library.delete_item(item),
                z if policy.of(library.shown_zone(z)) => library.delete_zone_item_forever(z, item),
                z => library.delete_zone_item(z, item),
            };
            match done {
                Ok(()) => jobs.jobs.step(&job, 1, 0, 0),
                Err(_) => jobs.jobs.step(&job, 0, 0, 1),
            }
        }
        for folder in body.folder_ids.iter().chain(&vaults) {
            if stopped || work.check().is_err() {
                stopped = true;
                break;
            }
            let zone = library.zone_holding_folder(folder);
            let done = match zone {
                z if !reachable(z) => Err(laniakea_core::Error::NotFound),
                ZoneKind::Public if policy.public => library.delete_folder_forever(folder),
                ZoneKind::Public => library.delete_folder(folder),
                z if policy.of(library.shown_zone(z)) => library.delete_zone_folder_forever(z, folder),
                z => library.delete_zone_folder(z, folder),
            };
            match done {
                Ok(_) => jobs.jobs.step(&job, 1, 0, 0),
                Err(_) => jobs.jobs.step(&job, 0, 0, 1),
            }
        }
        // What has a password of its own is locked in the trash.
        crate::protected::lock_gone_vaults(&jobs, &library);
        if stopped { jobs.jobs.stop(&job) } else { jobs.jobs.finish(&job) }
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
        let work = jobs.jobs.work(&job);
        for item in &ids {
            if work.check().is_err() {
                return jobs.jobs.stop(&job);
            }
            let zone = library.zone_of_item(item);
            // Asked again for each file: locking the zone stops the export there.
            let usable = zone == ZoneKind::Public || jobs.open_zones.is_open(&session, zone);
            let done = if usable {
                library.export_item(zone, item, &dir, &sealer, &|bytes| {
                    work.advance(bytes, needed);
                    work.check()
                })
            } else {
                Err(laniakea_core::Error::Locked)
            };
            match done {
                Ok(()) => jobs.jobs.step(&job, 1, 0, 0),
                Err(laniakea_core::Error::Cancelled) => return jobs.jobs.stop(&job),
                Err(_) => jobs.jobs.step(&job, 0, 0, 1),
            }
        }
        jobs.jobs.finish(&job);
    });
    Ok(Json(json!({ "id": id })))
}
