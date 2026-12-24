//! What a song says about itself, for the viewer: tags, properties, waveform and spectrogram, and its cover.
//! The media worker reads the file (docs/process-isolation.md); this side only keeps the answer beside the
//! thumbnails, so a song is read once and not every time it is opened.

use std::fs;

use laniakea_worker::AudioInfo;
use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::ids::{self, PUBLIC_ROOT};
use crate::library::Library;
use crate::media;

/// Bumped when the worker changes what it puts in an answer, so older kept answers are read again.
const ANALYSIS_VERSION: u32 = 3;

/// An answer kept on disk with what the file looked like when it was made, so a changed file is read again.
#[derive(Serialize, Deserialize)]
struct Kept {
    #[serde(default)]
    version: u32,
    size: i64,
    modified: i64,
    info: AudioInfo,
}

impl Library {
    /// The tags, properties, waveform and spectrogram of a public song. Kept after the first time; a song
    /// whose size or date changed is read again. The length it finds is also recorded for the listing.
    pub fn audio_info(&self, id: &str) -> Result<AudioInfo> {
        if !ids::is_valid_id(id) || id == PUBLIC_ROOT {
            return Err(Error::NotFound);
        }
        let (path, size, modified) = {
            let conn = self.db();
            let path = self.item_path(&conn, id)?;
            let (kind, size, modified): (String, i64, i64) =
                conn.query_row("SELECT kind, size, modified FROM items WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            if kind != "audio" {
                return Err(Error::Unsupported);
            }
            (path, size, modified)
        };
        let kept = self.layout.thumb_path(id).with_extension("audio");
        if let Some(found) = fs::read(&kept).ok().and_then(|b| serde_json::from_slice::<Kept>(&b).ok()) {
            if (found.version, found.size, found.modified) == (ANALYSIS_VERSION, size, modified) {
                return Ok(found.info);
            }
        }
        let info = self.decoder.audio_info(media::read_file(&path)?)?;
        if let Ok(json) = serde_json::to_vec(&Kept { version: ANALYSIS_VERSION, size, modified, info: info.clone() }) {
            // Nothing is lost if this cannot be kept: the next open reads the song again.
            let _ = media::store_thumbnail(&kept, &json);
        }
        if let Some(ms) = info.duration_ms.filter(|ms| *ms <= 7 * 24 * 3_600_000) {
            self.unsettle();
            let _ = self.db().execute("UPDATE items SET duration = ?1 WHERE id = ?2 AND kind = 'audio'", params![ms as i64, id]);
        }
        Ok(info)
    }

    /// The picture embedded in a song, as a thumbnail, made once. `NotFound` for a song without one (or one the
    /// worker cannot read), which is remembered so the file is not read again for every card.
    pub(crate) fn audio_cover(&self, source: &std::path::Path, dest: &std::path::Path) -> Result<()> {
        let none = dest.with_extension("nocover");
        if none.is_file() {
            return Err(Error::NotFound);
        }
        match self.decoder.audio_cover(media::read_file(source)?, media::THUMB_EDGE) {
            Ok((_, data)) => media::store_thumbnail(dest, &data),
            Err(Error::Unsupported | Error::Image) => {
                let _ = media::store_thumbnail(&none, b"");
                Err(Error::NotFound)
            }
            Err(err) => Err(err),
        }
    }
}
