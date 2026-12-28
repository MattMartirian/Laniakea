//! Folders with a password of their own: giving it, taking it away and hiding the name. They are opened, locked and given
//! another password like a protected zone (`zones.rs`).

use std::time::Instant;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use laniakea_core::{Error, Layout, Library, MovePlan, Protected, Stopped, VaultId, ZoneKind};
use serde::Deserialize;
use serde_json::{Value, json};
use zeroize::Zeroizing;

use super::jobs::space_and_blocked;
use super::zones::UNLOCK_TIME;
use super::{ApiError, ApiResult, allowed, blocking, library, session, vault_of};
use crate::jobs::JobKind;
use crate::protected::{DEFAULT_KDF, GuardianSealer, UnlockError, create_vault, lock_gone_vaults, open_index};
use crate::state::Shared;

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/vaults/check", post(check))
        .route("/vaults/protect", post(protect))
        .route("/vaults/unprotect", post(unprotect))
        .route("/vaults/name", post(set_name_hidden))
}

/// The vault a folder is, for what needs it open in this session.
fn open_vault(state: &Shared, headers: &HeaderMap, folder: &str) -> ApiResult<VaultId> {
    let id = vault_of(&*library(state)?, folder).ok_or(ApiError(StatusCode::NOT_FOUND, "not_found"))?;
    allowed(state, headers, ZoneKind::Vault(id)).map(|_| id)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FolderBody {
    folder_id: String,
    /// Files that cannot come are left out, instead of calling everything off.
    #[serde(default)]
    leave_out: bool,
}

/// What giving a folder a password, or taking away the one it has, would take before starting it.
async fn check(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<FolderBody>) -> ApiResult<Json<Value>> {
    allowed(&state, &headers, library(&state)?.zone_of_folder(&body.folder_id))?;
    let checked = blocking(&state, move |l| {
        let plan = match vault_of(l, &body.folder_id) {
            Some(id) => l.plan_open_up(id)?,
            None => l.plan_vault(&body.folder_id)?,
        };
        Ok(space_and_blocked(l, plan.space_needed(), &l.blocked_moves(&plan)))
    });
    Ok(Json(checked.await?))
}

fn check_room(library: &Library, plan: &MovePlan) -> laniakea_core::Result<()> {
    if library.space_missing(plan.space_needed()) > 0 { Err(Error::NoSpace) } else { Ok(()) }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProtectBody {
    folder_id: String,
    /// The folder's own.
    password: String,
    /// The master password, which has to open it too.
    master: String,
    #[serde(default)]
    hide_name: bool,
    #[serde(default)]
    leave_out: bool,
}

/// Ends a job with what the library answered. The folder has another id from now on.
fn end(state: &Shared, job: &str, done: Result<Protected, Stopped>) {
    match done {
        Ok(done) => {
            state.jobs.set_folder(job, done.folder);
            state.jobs.keep(job, done.kept);
            state.jobs.finish(job);
        }
        Err(stopped) => state.jobs.call_off(job, super::code_of(&stopped.error), stopped.file),
    }
}

/// Gives a folder a password of its own. Answers `ok: false` if the master password is wrong, after as long as any other
/// attempt; else the id of the job that moves what the folder holds to its place, encrypted.
async fn protect(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<ProtectBody>) -> ApiResult<Json<Value>> {
    let started = Instant::now();
    allowed(&state, &headers, library(&state)?.zone_holding_folder(&body.folder_id))?;
    let (own, master) = (Zeroizing::new(body.password.into_bytes()), Zeroizing::new(body.master.into_bytes()));
    if own.is_empty() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "invalid_request"));
    }
    let gate = state.zone_gate.lock().await;
    let (worker, folder) = (state.clone(), body.folder_id.clone());
    let begun = blocking(&state, move |l| {
        let plan = l.plan_vault(&folder)?;
        check_room(l, &plan)?;
        let (key, header) = match create_vault(&worker.guardian, &Layout::new(l.root()), &master, &own, DEFAULT_KDF) {
            Ok(made) => made,
            Err(UnlockError::WrongPassword) => return Ok(None),
            Err(_) => return Err(Error::WorkerUnavailable),
        };
        match l.begin_vault(&folder, body.hide_name, &header) {
            Ok(id) if open_index(&worker.guardian, l, ZoneKind::Vault(id), &key) => Ok(Some((id, key, plan.total()))),
            Ok(id) => l.drop_vault(id).and(Err(Error::Database)),
            Err(err) => {
                let _ = worker.guardian.lock(&key);
                Err(err)
            }
        }
    })
    .await?;
    let Some((id, key, total)) = begun else {
        drop(gate);
        tokio::time::sleep(UNLOCK_TIME.saturating_sub(started.elapsed())).await;
        return Ok(Json(json!({ "ok": false })));
    };
    // Whoever gives a folder a password goes on with it open.
    let zone = ZoneKind::Vault(id);
    state.zone_ids.lock().unwrap_or_else(|p| p.into_inner()).insert(zone, key);
    state.open_zones.mark_open(&session(&headers), zone);
    drop(gate);
    let job = state.jobs.add(JobKind::Protect, Some(body.folder_id.clone()), zone, total);
    let (answer, library) = (job.clone(), library(&state)?);
    tokio::task::spawn_blocking(move || {
        let done =
            library.fill_vault(id, &body.folder_id, body.leave_out, &GuardianSealer(state.clone()), &mut |done, failed| state.jobs.step(&job, done, 0, failed));
        lock_gone_vaults(&state, &library);
        end(&state, &job, done);
    });
    Ok(Json(json!({ "ok": true, "id": answer })))
}

/// Takes the password of a folder away, which has to be open. Answers with the id of the job that does it.
async fn unprotect(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<FolderBody>) -> ApiResult<Json<Value>> {
    let id = open_vault(&state, &headers, &body.folder_id)?;
    let total = blocking(&state, move |l| {
        let plan = l.plan_open_up(id)?;
        check_room(l, &plan)?;
        Ok(plan.total())
    })
    .await?;
    let job = state.jobs.add(JobKind::Unprotect, Some(body.folder_id), ZoneKind::Vault(id), total);
    let (answer, library) = (job.clone(), library(&state)?);
    tokio::task::spawn_blocking(move || {
        let done = library.open_up(id, body.leave_out, &GuardianSealer(state.clone()), &mut |done, failed| state.jobs.step(&job, done, 0, failed));
        lock_gone_vaults(&state, &library);
        end(&state, &job, done);
    });
    Ok(Json(json!({ "id": answer })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NameBody {
    folder_id: String,
    hidden: bool,
}

/// Hides the name of a folder while it is locked, or shows it again.
async fn set_name_hidden(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<NameBody>) -> ApiResult<Json<Value>> {
    let id = open_vault(&state, &headers, &body.folder_id)?;
    allowed(&state, &headers, library(&state)?.zone_holding_folder(&body.folder_id))?;
    blocking(&state, move |l| l.hide_vault_name(id, body.hidden)).await?;
    Ok(Json(json!({})))
}
