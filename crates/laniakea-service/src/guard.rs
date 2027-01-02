//! Who may talk to the service, and the headers every answer carries.
//!
//! - The service listens on loopback only.
//! - `Host` must be our own address, which stops DNS rebinding: a web page on
//!   another site cannot reach the service through a name that resolves to
//!   127.0.0.1.
//! - The desktop window opens `/launch?token=…` once; that single-use token
//!   becomes a session cookie (`HttpOnly`, `SameSite=Strict`). Every API call
//!   needs that cookie.
//! - Requests that change something must come from our own origin.

use axum::body::Body;
use axum::extract::{Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;

use crate::state::{Shared, same_secret, secret};

pub const COOKIE: &str = "laniakea_session";

/// `ipc:` and `http://ipc.localhost` are how the desktop shell's native
/// dialogs answer; nothing else may be fetched.
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
    img-src 'self' blob: data:; connect-src 'self' ipc: http://ipc.localhost; object-src 'none'; \
    base-uri 'none'; frame-ancestors 'none'; form-action 'none'";

/// The session id the request's cookie carries (not yet checked).
pub fn session_of(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}

pub fn has_session(state: &Shared, headers: &HeaderMap) -> bool {
    let Some(id) = session_of(headers) else { return false };
    let sessions = state.sessions.lock().unwrap_or_else(|p| p.into_inner());
    sessions.contains(id)
}

fn forbidden() -> Response {
    (StatusCode::FORBIDDEN, "forbidden").into_response()
}

/// Runs first on every request: host check and security headers.
pub async fn outer(State(state): State<Shared>, request: Request, next: Next) -> Response {
    let host_ok = request.headers().get(header::HOST).and_then(|h| h.to_str().ok()) == Some(state.host.as_str());
    if !host_ok {
        return forbidden();
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert("cross-origin-resource-policy", HeaderValue::from_static("same-origin"));
    response
}

/// Guards `/api`: a valid session, and our own origin for writes.
pub async fn api(State(state): State<Shared>, request: Request, next: Next) -> Response {
    if !has_session(&state, request.headers()) {
        return (StatusCode::UNAUTHORIZED, "no_session").into_response();
    }
    if !matches!(*request.method(), Method::GET | Method::HEAD) {
        let origin = request.headers().get(header::ORIGIN).and_then(|o| o.to_str().ok());
        if origin != Some(state.origin.as_str()) {
            return forbidden();
        }
    }
    state.wait_ready().await;
    let path = request.uri().path();
    if (state.backup.holds_files() && crate::backup::needs_files(path)) || (state.backup.holds_zones() && crate::backup::needs_zones(path)) {
        return (StatusCode::CONFLICT, axum::Json(serde_json::json!({ "error": "backup_running" }))).into_response();
    }
    let mut response = next.run(request).await;
    // No answer of the API is kept by the window, on disk or in memory: a thumbnail or a name that is public
    // today may move to a protected zone tomorrow, and a kept copy would outlive the move (INV-S5, INV-S11).
    // The one exception is the window's own: the thumbnails of Public it showed last, in memory only and dropped
    // whenever the library changes (`ui/src/lib/thumb-cache.ts`).
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

#[derive(Deserialize)]
pub struct LaunchQuery {
    token: String,
}

/// Exchanges the single-use launch token for a session cookie.
pub async fn launch(State(state): State<Shared>, Query(query): Query<LaunchQuery>) -> Response {
    let valid = {
        let mut slot = state.launch_token.lock().unwrap_or_else(|p| p.into_inner());
        let ok = slot.as_deref().is_some_and(|t| same_secret(t, &query.token));
        if ok {
            *slot = None;
        }
        ok
    };
    if !valid {
        return forbidden();
    }
    let id = secret();
    state.sessions.lock().unwrap_or_else(|p| p.into_inner()).insert(id.clone());
    let cookie = format!("{COOKIE}={id}; Path=/; HttpOnly; SameSite=Strict");
    let mut response = Redirect::to("/").into_response();
    response.headers_mut().insert(header::SET_COOKIE, HeaderValue::from_str(&cookie).expect("ascii"));
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    // Earlier versions let the window keep thumbnails for a week. Whatever is left of that goes at every start.
    response.headers_mut().insert("clear-site-data", HeaderValue::from_static("\"cache\""));
    response
}

/// Shown instead of the app when the page has no session (for example, a
/// browser pointed at the port by hand).
pub fn no_session_page() -> Response {
    let body = "<!doctype html><meta charset=utf-8><title>Laniakea</title>\
        <p style=\"font-family:sans-serif\">Open Laniakea from its desktop app.</p>";
    (StatusCode::UNAUTHORIZED, [(header::CONTENT_TYPE, "text/html; charset=utf-8")], Body::from(body)).into_response()
}
