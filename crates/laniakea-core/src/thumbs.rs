//! Thumbnails are made once, on first request, and kept under `index/thumbs`
//! (GDD P2.4). Public items only: protected zones will keep theirs encrypted.

use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

use crate::error::{Error, Result};
use crate::ids::{self, PUBLIC_ROOT};
use crate::library::Library;
use crate::media;

impl Library {
    /// Path and content type of an item's thumbnail, rendering it first if
    /// it does not exist yet. Blocking and possibly slow (image decoding).
    pub fn thumbnail(&self, id: &str) -> Result<(PathBuf, &'static str)> {
        if !ids::is_valid_id(id) || id == PUBLIC_ROOT {
            return Err(Error::NotFound);
        }
        let dest = self.layout.thumb_path(id);
        if !dest.is_file() {
            let source = {
                let conn = self.db();
                self.item_path(&conn, id)?
            };
            // A video has no thumbnail until the player supplies a frame: nothing here decodes video. A song's
            // is the picture embedded in it, taken out by the media worker; one without has none.
            if media::has_audio_extension(&source) {
                self.audio_cover(&source, &dest)?;
            } else if media::has_video_extension(&source) {
                return Err(Error::NotFound);
            } else {
                let (_, data) = self.decoder.thumbnail(media::read_file(&source)?, media::THUMB_EDGE)?;
                media::store_thumbnail(&dest, &data)?;
            }
        }
        let mut head = [0u8; 8];
        let n = File::open(&dest)?.read(&mut head)?;
        Ok((dest, media::thumb_mime(&head[..n])))
    }

    /// A picture the viewer can show of an image the browser cannot draw itself (a TIFF): the media worker draws
    /// it again as a JPEG or PNG that fits `PREVIEW_EDGE`. Nothing is stored.
    pub fn item_preview(&self, id: &str) -> Result<(&'static str, Vec<u8>)> {
        if !ids::is_valid_id(id) || id == PUBLIC_ROOT {
            return Err(Error::NotFound);
        }
        let source = {
            let conn = self.db();
            self.item_path(&conn, id)?
        };
        if media::has_video_extension(&source) || media::has_audio_extension(&source) {
            return Err(Error::Unsupported);
        }
        let (_, data) = self.decoder.thumbnail(media::read_file(&source)?, media::PREVIEW_EDGE)?;
        Ok((media::thumb_mime(&data[..data.len().min(8)]), data))
    }

    /// Like [`Library::item_preview`], for an item of an open protected zone.
    pub fn zone_item_preview(&self, kind: crate::model::ZoneKind, id: &str, sealer: &dyn crate::sealer::Sealer) -> Result<(&'static str, Vec<u8>)> {
        let (plain, _) = self.zone_item_file(kind, id, sealer)?;
        let (_, data) = self.decoder.thumbnail(plain.to_vec(), media::PREVIEW_EDGE)?;
        Ok((media::thumb_mime(&data[..data.len().min(8)]), data))
    }

    /// The camera data and place of a public photo, read by the media worker. Nothing is stored: it is read
    /// when asked and only shown. A video, or a file with none, gives an empty list.
    pub fn item_exif(&self, id: &str) -> Result<Vec<laniakea_worker::ExifEntry>> {
        if !ids::is_valid_id(id) || id == PUBLIC_ROOT {
            return Err(Error::NotFound);
        }
        let source = {
            let conn = self.db();
            self.item_path(&conn, id)?
        };
        if media::has_video_extension(&source) || media::has_audio_extension(&source) {
            return Ok(Vec::new());
        }
        self.decoder.exif(media::read_file(&source)?)
    }

    /// Like [`Library::item_exif`], for an item of an open protected zone: the decrypted bytes stay in memory.
    pub fn zone_item_exif(&self, kind: crate::model::ZoneKind, id: &str, sealer: &dyn crate::sealer::Sealer) -> Result<Vec<laniakea_worker::ExifEntry>> {
        let (plain, mime) = self.zone_item_file(kind, id, sealer)?;
        if mime.starts_with("video/") || mime.starts_with("audio/") {
            return Ok(Vec::new());
        }
        self.decoder.exif(plain.to_vec())
    }

    /// Records what the player learned about a video it opened: its real size and length. Only for a video.
    pub fn set_video_meta(&self, id: &str, width: u32, height: u32, duration_ms: u64) -> Result<()> {
        // Generous limits, only to refuse nonsense from a damaged file.
        if !(1..=16_384).contains(&width) || !(1..=16_384).contains(&height) || duration_ms > 7 * 24 * 3_600_000 {
            return Err(Error::InvalidRequest);
        }
        if !ids::is_valid_id(id) || id == PUBLIC_ROOT {
            return Err(Error::NotFound);
        }
        self.unsettle();
        let changed = self.db().execute(
            "UPDATE items SET width = ?1, height = ?2, duration = ?3 WHERE id = ?4 AND kind = 'video'",
            rusqlite::params![width, height, duration_ms as i64, id],
        )?;
        if changed == 0 { Err(Error::NotFound) } else { Ok(()) }
    }

    /// Records the length of a song the player opened. Only for audio.
    pub fn set_audio_meta(&self, id: &str, duration_ms: u64) -> Result<()> {
        if duration_ms > 7 * 24 * 3_600_000 {
            return Err(Error::InvalidRequest);
        }
        if !ids::is_valid_id(id) || id == PUBLIC_ROOT {
            return Err(Error::NotFound);
        }
        self.unsettle();
        let changed = self.db().execute("UPDATE items SET duration = ?1 WHERE id = ?2 AND kind = 'audio'", rusqlite::params![duration_ms as i64, id])?;
        if changed == 0 { Err(Error::NotFound) } else { Ok(()) }
    }

    /// Replaces a video's thumbnail with a frame the player drew. The picture is decoded and drawn again by
    /// the media worker, so what is stored is never the bytes that arrived. The thumbnail it replaces is kept
    /// aside until [`Library::restore_thumbnail`] or the next replacement.
    pub fn set_item_thumbnail(&self, id: &str, frame: Vec<u8>) -> Result<()> {
        let dest = self.video_thumb_path(id)?;
        let (_, data) = self.decoder.thumbnail(frame, media::THUMB_EDGE)?;
        let prev = dest.with_extension("prev");
        std::fs::create_dir_all(dest.parent().ok_or(Error::Database)?)?;
        // An empty `.prev` means "there was none".
        if dest.is_file() {
            std::fs::rename(&dest, &prev)?;
        } else {
            File::create(&prev)?;
        }
        if let Err(err) = media::store_thumbnail(&dest, &data) {
            let _ = std::fs::rename(&prev, &dest);
            return Err(err);
        }
        Ok(())
    }

    /// Puts back the thumbnail that [`Library::set_item_thumbnail`] replaced.
    pub fn restore_thumbnail(&self, id: &str) -> Result<()> {
        let dest = self.video_thumb_path(id)?;
        let prev = dest.with_extension("prev");
        let len = std::fs::metadata(&prev).map_err(|_| Error::NotFound)?.len();
        if len == 0 {
            let _ = std::fs::remove_file(&dest);
            std::fs::remove_file(&prev)?;
        } else {
            std::fs::rename(&prev, &dest)?;
        }
        Ok(())
    }

    fn video_thumb_path(&self, id: &str) -> Result<PathBuf> {
        if !ids::is_valid_id(id) || id == PUBLIC_ROOT {
            return Err(Error::NotFound);
        }
        let is_video: bool = self.db().query_row("SELECT kind = 'video' FROM items WHERE id = ?1", [id], |r| r.get(0))?;
        if !is_video {
            return Err(Error::Unsupported);
        }
        Ok(self.layout.thumb_path(id))
    }
}
