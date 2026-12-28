//! What is remembered about videos and songs: size, length, where the user left them, equalizer and marks.

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{ApiResult, blocking, public_item};
use crate::state::Shared;

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/items/{id}/video-meta", post(set_video_meta))
        .route("/items/{id}/audio-meta", post(set_audio_meta))
        .route("/items/{id}/resume", get(get_resume).post(set_resume))
        .route("/items/{id}/eq", get(get_eq).post(set_eq))
        .route("/items/{id}/marks", get(list_marks).post(add_mark))
        .route("/items/{id}/marks/{mark}/rename", post(rename_mark))
        .route("/items/{id}/marks/{mark}/delete", post(delete_mark))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VideoMeta {
    width: u32,
    height: u32,
    duration_ms: u64,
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
