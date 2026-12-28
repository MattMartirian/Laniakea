//! What a song says about itself, for the viewer: tags, properties, waveform and spectrogram, and its cover.
//! The media worker reads the file (docs/process-isolation.md); this side only keeps the answer beside the
//! thumbnails, so a song is read once and not every time it is opened.

use std::fs;

use laniakea_worker::AudioInfo;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::ids::{self, PUBLIC_ROOT};
use crate::library::Library;
use crate::media;
use crate::model::ZoneKind;
use crate::sealer::Sealer;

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
    /// The tags, properties, waveform and spectrogram of a song. Kept after the first time (that of a protected zone,
    /// in its encrypted index); a song whose size or date changed is read again. The length it finds is also recorded
    /// for the listing.
    pub fn audio_info(&self, id: &str, sealer: &dyn Sealer) -> Result<AudioInfo> {
        if !ids::is_valid_id(id) || id == PUBLIC_ROOT {
            return Err(Error::NotFound);
        }
        let zone = self.zone_of_item(id);
        let (kind, size, modified): (String, i64, i64) = self.with_item(id, |conn| {
            Ok(conn.query_row("SELECT kind, size, modified FROM items WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?)
        })?;
        if kind != "audio" {
            return Err(Error::Unsupported);
        }
        let kept = self.layout.thumb_path(id).with_extension("audio");
        let found = match zone {
            ZoneKind::Public => fs::read(&kept).ok(),
            _ => {
                self.with_zone(zone, |conn| Ok(conn.query_row("SELECT CAST(audio AS BLOB) FROM extras WHERE item_id = ?1", [id], |r| r.get(0))?)).ok().flatten()
            }
        };
        if let Some(found) = found.and_then(|b| serde_json::from_slice::<Kept>(&b).ok())
            && (found.version, found.size, found.modified) == (ANALYSIS_VERSION, size, modified)
        {
            return Ok(found.info);
        }
        let song = match zone {
            ZoneKind::Public => media::read_file(&self.with_item(id, |conn| self.item_path(conn, id))?)?,
            _ => self.open_sealed(zone, id, sealer)?.read_all(media::MAX_FILE)?.to_vec(),
        };
        let info = self.decoder.audio_info(song)?;
        if let Ok(json) = serde_json::to_string(&Kept { version: ANALYSIS_VERSION, size, modified, info: info.clone() }) {
            // Nothing is lost if this cannot be kept: the next open reads the song again.
            let _ = match zone {
                ZoneKind::Public => media::store_thumbnail(&kept, json.as_bytes()),
                _ => self.with_zone(zone, |conn| {
                    let sql = "INSERT INTO extras (item_id, audio) VALUES (?1, ?2) ON CONFLICT(item_id) DO UPDATE SET audio = ?2";
                    Ok(conn.execute(sql, params![id, json]).map(drop)?)
                }),
            };
        }
        if let Some(ms) = info.duration_ms.filter(|ms| *ms <= 7 * 24 * 3_600_000) {
            self.unsettle();
            let sql = "UPDATE items SET duration = ?1 WHERE id = ?2 AND kind = 'audio'";
            let _ = self.with_item(id, |conn| Ok(conn.execute(sql, params![ms as i64, id])?));
        }
        Ok(info)
    }

    /// Like [`Library::audio_cover`], for a song of an open protected zone. The caller keeps the picture.
    pub(crate) fn zone_audio_cover(&self, zone: ZoneKind, id: &str, sealer: &dyn Sealer) -> Result<Vec<u8>> {
        let none = |conn: &Connection| Ok(conn.query_row("SELECT no_cover FROM extras WHERE item_id = ?1", [id], |r| r.get(0)).optional()?);
        if self.with_zone(zone, none)? == Some(true) {
            return Err(Error::NotFound);
        }
        let song = self.open_sealed(zone, id, sealer)?.read_all(media::MAX_FILE);
        match song.and_then(|song| self.decoder.audio_cover(song.to_vec(), media::THUMB_EDGE)) {
            Ok((_, data)) => Ok(data),
            Err(Error::Unsupported | Error::Image) => {
                let sql = "INSERT INTO extras (item_id, no_cover) VALUES (?1, 1) ON CONFLICT(item_id) DO UPDATE SET no_cover = 1";
                self.with_zone(zone, |conn| Ok(conn.execute(sql, [id])?))?;
                Err(Error::NotFound)
            }
            Err(err) => Err(err),
        }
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
