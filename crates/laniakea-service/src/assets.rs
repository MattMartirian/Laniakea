//! The web UI (`ui/dist`, built with `npm run build`). Release builds embed
//! it in the binary; debug builds read it from disk, so a UI rebuild shows up
//! without recompiling Rust.

use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use rust_embed::Embed;

use crate::guard::{has_session, no_session_page};
use crate::state::Shared;

#[derive(Embed)]
#[folder = "../../ui/dist"]
struct Ui;

pub async fn serve(State(state): State<Shared>, headers: HeaderMap, uri: Uri) -> Response {
    if !has_session(&state, &headers) {
        return no_session_page();
    }
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    let Some(file) = Ui::get(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // Built assets have content hashes in their names; the page itself must
    // always be fresh so a new build is picked up.
    let cache = if path.starts_with("assets/") { "private, max-age=31536000, immutable" } else { "no-cache" };
    (
        [
            (header::CONTENT_TYPE, file.metadata.mimetype().to_owned()),
            (header::CACHE_CONTROL, cache.to_owned()),
        ],
        Body::from(file.data.into_owned()),
    )
        .into_response()
}
