//! The bytes of an item: the file, its thumbnail, a preview, and what the file says about itself.

use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use laniakea_core::{Library, SealedReader, ZoneKind};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

use super::{ApiError, ApiResult, allowed, blocking, library, own_item};
use crate::protected::GuardianSealer;
use crate::range::{self, Wanted};
use crate::state::Shared;

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/items/{id}/thumb", post(set_thumbnail).layer(DefaultBodyLimit::max(MAX_FRAME)))
        .route("/items/{id}/thumb/undo", post(restore_thumbnail))
        .route("/items/{id}/thumb", get(thumb))
        .route("/items/{id}/file", get(file))
        .route("/items/{id}/exif", get(exif))
        .route("/items/{id}/audio-info", get(audio_info))
        .route("/items/{id}/preview", get(preview))
}

/// The most a frame sent as a thumbnail may weigh. The media worker decodes it and draws it again.
const MAX_FRAME: usize = 4 * 1024 * 1024;

async fn set_thumbnail(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>, frame: Bytes) -> ApiResult<Json<Value>> {
    own_item(&state, &headers, &id)?;
    let _slot = state.thumb_jobs.acquire().await.map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "busy"))?;
    let sealer = GuardianSealer(state.clone());
    blocking(&state, move |l| l.set_item_thumbnail(&id, frame.to_vec(), &sealer)).await?;
    Ok(Json(json!({})))
}

async fn restore_thumbnail(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    own_item(&state, &headers, &id)?;
    let sealer = GuardianSealer(state.clone());
    blocking(&state, move |l| l.restore_thumbnail(&id, &sealer)).await?;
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

/// Streams a file of a protected zone, opening it a piece at a time and only the part that was asked for. The next piece
/// is opened when the last has been taken, so a paused video holds one in memory. Locking the zone cuts it.
async fn send_sealed(mut reader: SealedReader<GuardianSealer>, mime: &'static str, request: &HeaderMap) -> ApiResult<Response> {
    const PIECE: u64 = 256 * 1024;
    let len = reader.len();
    let (part, start, left) = match wanted(request, len) {
        Wanted::Unsatisfiable => return Ok(unsatisfiable(len)),
        Wanted::Whole => (None, 0, len),
        Wanted::Part(start, end) => (Some((start, end)), start, end - start + 1),
    };
    reader.seek(SeekFrom::Start(start)).map_err(|_| ApiError(StatusCode::NOT_FOUND, "not_found"))?;
    let pieces = futures_util::stream::try_unfold((reader, left), |(mut reader, left)| async move {
        if left == 0 {
            return Ok(None);
        }
        let read = tokio::task::spawn_blocking(move || {
            let mut piece = vec![0; left.min(PIECE) as usize];
            reader.read_exact(&mut piece).map(|()| (reader, piece))
        });
        let (reader, piece) = read.await.map_err(std::io::Error::other)??;
        let left = left - piece.len() as u64;
        Ok::<_, std::io::Error>(Some((Bytes::from(piece), (reader, left))))
    });
    let mut response = Body::from_stream(pieces).into_response();
    describe(&mut response, mime, len, part);
    Ok(response)
}

/// Bytes held in memory, such as a thumbnail of a protected zone.
pub(super) fn send_bytes(bytes: &[u8], mime: &'static str, request: &HeaderMap) -> Response {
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
    // Bounded: rendering many thumbnails at once would starve the rest. The window calls off the ones that scroll away:
    // one still in line here goes with its request, and one already being made keeps its place until it is done, or the
    // next ones would pile up behind it in the media worker.
    let slot = state.thumb_jobs.clone().acquire_owned().await.map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "busy"))?;
    let zone = allowed(&state, &headers, library(&state)?.zone_of_item(&id))?;
    if zone != ZoneKind::Public {
        let sealer = GuardianSealer(state.clone());
        let made = move |l: &Library| {
            let _slot = slot;
            l.zone_thumbnail(zone, &id, &sealer)
        };
        let (bytes, mime) = blocking(&state, made).await?;
        return Ok(send_bytes(&bytes, mime, &headers));
    }
    let made = move |l: &Library| {
        let _slot = slot;
        l.thumbnail(&id)
    };
    let (path, mime) = blocking(&state, made).await?;
    send_file(path, mime, &headers).await
}

async fn file(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Response> {
    let zone = allowed(&state, &headers, library(&state)?.zone_of_item(&id))?;
    if zone != ZoneKind::Public {
        let sealer = GuardianSealer(state.clone());
        let (reader, mime) = blocking(&state, move |l| l.zone_item_reader(zone, &id, sealer)).await?;
        return send_sealed(reader, mime, &headers).await;
    }
    let (path, mime) = blocking(&state, move |l| l.item_file(&id)).await?;
    send_file(path, mime, &headers).await
}

/// A picture of an image the browser cannot draw (a TIFF), made by the media worker: a JPEG or PNG that fits 4096 px.
/// Not kept anywhere. It needs the same access as the file.
async fn preview(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Response> {
    let zone = allowed(&state, &headers, library(&state)?.zone_of_item(&id))?;
    let (mime, data) = if zone != ZoneKind::Public {
        let sealer = GuardianSealer(state.clone());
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
        let sealer = GuardianSealer(state.clone());
        blocking(&state, move |l| l.zone_item_exif(zone, &id, &sealer)).await?
    } else {
        blocking(&state, move |l| l.item_exif(&id)).await?
    };
    Ok(Json(json!({ "entries": entries })))
}

/// What a song says about itself and how it looks, read by the media worker and kept.
async fn audio_info(State(state): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Json<laniakea_core::AudioInfo>> {
    own_item(&state, &headers, &id)?;
    let sealer = GuardianSealer(state.clone());
    Ok(Json(blocking(&state, move |l| l.audio_info(&id, &sealer)).await?))
}
