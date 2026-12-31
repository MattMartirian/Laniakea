//! Moving items and folders, inside a zone or between two, and taking it back.
//!
//! What stays in its zone moves at once and the answer says what happened. What changes zone is copied and verified, so
//! it runs as a job, and what it did is asked for when it ends.

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use laniakea_core::{Library, MovePlan, ZoneKind};
use serde::Deserialize;
use serde_json::{Value, json};

use super::jobs::space_and_blocked;
use super::{ApiError, ApiResult, allowed, blocking, library, open_zones_of, told_zone};
use crate::jobs::JobKind;
use crate::protected::GuardianSealer;
use crate::state::Shared;

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/jobs/move", post(start_move))
        .route("/jobs/move/check", post(check_move))
        .route("/jobs/move/result", post(move_result))
        .route("/jobs/move/undo", post(undo_move))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MoveBody {
    #[serde(default)]
    item_ids: Vec<String>,
    #[serde(default)]
    folder_ids: Vec<String>,
    folder_id: String,
    /// Files that cannot come are left out, instead of calling everything off.
    #[serde(default)]
    leave_out: bool,
}

impl MoveBody {
    fn plan(&self, library: &Library, open: &[ZoneKind]) -> laniakea_core::Result<MovePlan> {
        library.plan_move(&self.item_ids, &self.folder_ids, &self.folder_id, open)
    }
}

fn check_room(library: &Library, needed: u64) -> laniakea_core::Result<()> {
    if library.space_missing(needed) > 0 { Err(laniakea_core::Error::NoSpace) } else { Ok(()) }
}

/// What a move would take before starting it, like the check of an import.
async fn check_move(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<MoveBody>) -> ApiResult<Json<Value>> {
    let open = open_zones_of(&state, &headers);
    let checked = blocking(&state, move |l| {
        let plan = body.plan(l, &open)?;
        Ok(space_and_blocked(l, plan.space_needed(), &l.blocked_moves(&plan)))
    });
    Ok(Json(checked.await?))
}

/// Moves items and folders. Answers `result` when it was done at once, or the `id` of the job that does
/// it, with the zone it belongs to: the least visible of those it touches.
async fn start_move(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<MoveBody>) -> ApiResult<Json<Value>> {
    let (open, leave_out) = (open_zones_of(&state, &headers), body.leave_out);
    let sealer = GuardianSealer(state.clone());
    let started = blocking(&state, move |l| {
        let plan = body.plan(l, &open)?;
        if plan.crosses() {
            check_room(l, plan.space_needed())?;
            return Ok(Err((plan, body.folder_id)));
        }
        Ok(Ok(l.move_plan(plan, leave_out, &sealer, &mut |_| {}).map_err(|stopped| stopped.error)?))
    });
    let (plan, folder) = match started.await? {
        Ok(report) => return Ok(Json(json!({ "id": null, "result": report }))),
        Err(later) => later,
    };
    let zone = plan.most_private_zone();
    let id = state.jobs.add(JobKind::Move, Some(folder), zone, plan.total());
    state.jobs.set_bytes(&id, plan.bytes());
    let (job, library) = (id.clone(), library(&state)?);
    let told = told_zone(&library, zone);
    tokio::task::spawn_blocking(move || {
        let done = library.move_plan(plan, leave_out, &GuardianSealer(state.clone()), &mut state.jobs.work(&job));
        match done {
            Ok(report) => {
                state.jobs.keep(&job, report.kept);
                state.jobs.set_result(&job, json!(report));
                state.jobs.finish(&job);
            }
            Err(stopped) => state.jobs.call_off(&job, super::code_of(&stopped.error), stopped.file),
        }
    });
    Ok(Json(json!({ "id": id, "zone": told, "result": null })))
}

#[derive(Deserialize)]
struct ResultBody {
    id: String,
}

/// What a move that ran as a job did. Known for as long as the job is listed.
async fn move_result(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<ResultBody>) -> ApiResult<Json<Value>> {
    let (zone, result) = state.jobs.result(&body.id).ok_or(ApiError(StatusCode::NOT_FOUND, "not_found"))?;
    allowed(&state, &headers, zone)?;
    Ok(Json(result))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UndoBody {
    /// Where each item and folder is now, and the folder it came from.
    #[serde(default)]
    items: Vec<UndoStep>,
    #[serde(default)]
    folders: Vec<UndoStep>,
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

impl UndoBody {
    /// One plan for each folder that gets something back.
    fn plans(&self, library: &Library, open: &[ZoneKind]) -> laniakea_core::Result<Vec<MovePlan>> {
        let mut targets: Vec<&str> = self.folders.iter().chain(&self.items).map(|step| step.folder_id.as_str()).collect();
        targets.sort_unstable();
        targets.dedup();
        let to = |steps: &[UndoStep], target: &str| -> Vec<String> { steps.iter().filter(|s| s.folder_id == target).map(|s| s.id.clone()).collect() };
        targets.into_iter().map(|target| library.plan_move(&to(&self.items, target), &to(&self.folders, target), target, open)).collect()
    }
}

/// Takes a move back: everything goes to the folder it came from, then the tags the move had made visible in the
/// target zone are forgotten when no file there uses them. A zone that is locked by now is off limits, as ever.
async fn undo_move(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<UndoBody>) -> ApiResult<Json<Value>> {
    for tags in &body.new_tags {
        allowed(&state, &headers, tags.zone)?;
    }
    let open = open_zones_of(&state, &headers);
    let (plans, body) = blocking(&state, move |l| {
        let plans = body.plans(l, &open)?;
        check_room(l, plans.iter().map(MovePlan::space_needed).sum())?;
        Ok((plans, body))
    })
    .await?;
    let zones = plans.iter().map(MovePlan::most_private_zone).chain(body.new_tags.iter().map(|tags| tags.zone));
    let zone = zones.fold(ZoneKind::Public, |least, zone| if least.is_more_visible_than(zone) { zone } else { least });
    let id = state.jobs.add(JobKind::Move, None, zone, plans.iter().map(MovePlan::total).sum());
    state.jobs.set_bytes(&id, plans.iter().map(MovePlan::bytes).sum());
    let (job, library) = (id.clone(), library(&state)?);
    tokio::task::spawn_blocking(move || {
        let sealer = GuardianSealer(state.clone());
        let mut kept = 0;
        let mut work = state.jobs.work(&job);
        for plan in plans {
            work.next_part();
            match library.move_plan(plan, true, &sealer, &mut work) {
                Ok(report) => kept += report.kept,
                Err(stopped) => return state.jobs.call_off(&job, super::code_of(&stopped.error), stopped.file),
            }
        }
        for tags in &body.new_tags {
            let _ = library.forget_new_tags(tags.zone, &tags.names);
        }
        state.jobs.keep(&job, kept);
        state.jobs.finish(&job);
    });
    Ok(Json(json!({ "id": id })))
}
