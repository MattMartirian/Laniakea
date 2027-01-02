//! Opening and closing the protected zones, and their passwords.

use std::time::Duration;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use laniakea_core::ZoneKind;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{ApiError, ApiResult, blocking, open_zones_of, session};
use crate::state::Shared;

/// Every unlock attempt takes at least this long, right or wrong (OD-16, INV-S6). On a slow computer the passwords take
/// longer than this, and there a failure takes the same because it always checks as many (`protected::make_up`).
pub(super) const UNLOCK_TIME: Duration = Duration::from_millis(700);

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/unlock", post(unlock))
        .route("/unlock-all", post(unlock_all))
        .route("/protected/settings", get(protected_settings).post(set_protected_settings))
        .route("/protected/master-password", post(change_master_password))
        .route("/protected/zone-password", post(change_zone_password))
        .route("/lock", post(lock))
        .route("/activity", post(activity))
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

/// Opens a protected zone for this session: the key guardian checks the password against the zone's own
/// password or the master. Every attempt takes at least the same time, right or wrong, and every failure
/// answers the same (OD-16, INV-S6).
async fn unlock(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<UnlockBody>) -> Json<Value> {
    let started = std::time::Instant::now();
    let session = session(&headers);
    let gate = state.zone_gate.lock().await;
    let open = open_zones_of(&state, &headers);
    let password = zeroize::Zeroizing::new(body.password.into_bytes());
    let zone = body.zone;
    let worker = state.clone();
    let library = state.library();
    let opened = tokio::task::spawn_blocking(move || {
        let Some(library) = library else {
            crate::protected::make_up(&worker.guardian, &password, 0);
            return None;
        };
        // A folder in a zone this session has not opened does not exist for it.
        let layout = laniakea_core::Layout::new(library.root());
        if !library.zones_around(zone)[1..].iter().all(|around| *around == ZoneKind::Public || open.contains(around)) {
            crate::protected::make_up(&worker.guardian, &password, 0);
            return None;
        }
        let allowed = worker.master_unlocks_single.load(std::sync::atomic::Ordering::Relaxed);
        let id = crate::protected::unlock_zone(&worker.guardian, &layout, zone, &password, allowed).ok()?;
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
    let password = zeroize::Zeroizing::new(body.password.into_bytes());
    let worker = state.clone();
    let library = state.library();
    let opened = tokio::task::spawn_blocking(move || {
        let library = library?;
        let mut zones = Vec::new();
        if crate::protected::unlock_all(&worker.guardian, &library, &password, &mut zones).is_err() {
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

/// Gives a protected zone its own password, changes it, or takes it away. That of a folder can only be changed here, and
/// while it is open. `current` is the zone's own
/// password or the master password.
async fn change_zone_password(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<ZonePasswordBody>) -> ApiResult<Json<Value>> {
    if body.zone == ZoneKind::Public {
        return Err(ApiError(StatusCode::BAD_REQUEST, "invalid_request"));
    }
    if matches!(body.zone, ZoneKind::Vault(_)) {
        super::allowed(&state, &headers, body.zone)?;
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
    master_unlocks_single: Option<bool>,
    lock_on_sleep: Option<bool>,
    lock_on_screen_lock: Option<bool>,
}

async fn protected_settings(State(state): State<Shared>) -> Json<Value> {
    let config = crate::config::Config::load(&state.config_path);
    Json(json!({
        "masterUnlocksSingle": config.master_unlocks_single,
        "lockOnSleep": config.lock_on_sleep,
        "lockOnScreenLock": config.lock_on_screen_lock,
    }))
}

/// Saves how protected zones open and lock. What is not sent stays as it was.
async fn set_protected_settings(State(state): State<Shared>, Json(body): Json<ProtectedSettings>) -> ApiResult<Json<Value>> {
    let path = state.config_path.clone();
    let mut config = crate::config::Config::load(&path);
    config.master_unlocks_single = body.master_unlocks_single.unwrap_or(config.master_unlocks_single);
    config.lock_on_sleep = body.lock_on_sleep.unwrap_or(config.lock_on_sleep);
    config.lock_on_screen_lock = body.lock_on_screen_lock.unwrap_or(config.lock_on_screen_lock);
    config.save(&path).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "config"))?;
    state.master_unlocks_single.store(config.master_unlocks_single, std::sync::atomic::Ordering::Relaxed);
    Ok(Json(json!({})))
}

/// The longest time without use that can be set: a day.
const MAX_IDLE_MINUTES: u32 = 24 * 60;

#[derive(Deserialize)]
struct ActivityBody {
    /// How long the app may go without use before the protected zones lock. 0 is for ever.
    minutes: u32,
}

/// The window says that somebody is using it (`auto_lock.rs`).
async fn activity(State(state): State<Shared>, Json(body): Json<ActivityBody>) -> Json<Value> {
    let minutes = body.minutes.min(MAX_IDLE_MINUTES);
    state.idle.used((minutes > 0).then(|| Duration::from_secs(60 * u64::from(minutes))));
    Json(json!({}))
}

#[derive(Deserialize)]
struct LockBody {
    #[serde(default)]
    zone: Option<ZoneKind>,
}

/// Locks one zone with the folders in it that have a password, just one of those, or everything when no zone is given.
async fn lock(State(state): State<Shared>, headers: HeaderMap, Json(body): Json<LockBody>) -> Json<Value> {
    let _gate = state.zone_gate.lock().await;
    let session = session(&headers);
    if let (Some(zone), Some(library)) = (body.zone, state.library()) {
        library.open_vaults_in(zone).into_iter().for_each(|vault| state.open_zones.lock(&session, Some(vault)));
    }
    state.open_zones.lock(&session, body.zone);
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
