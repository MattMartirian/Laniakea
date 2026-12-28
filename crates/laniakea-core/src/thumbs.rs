//! Thumbnails are made once, on first request, and kept under `index/thumbs`
//! (GDD P2.4). Those of a protected zone are sealed and kept inside it.

use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::PathBuf;

use crate::error::{Error, Result};
use crate::ids::{self, PUBLIC_ROOT};
use crate::library::Library;
use crate::media;
use crate::model::{ItemKind, ZoneKind};
use crate::sealer::Sealer;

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
            } else if !media::has_image_extension(&source) {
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
        if !media::has_image_extension(&source) {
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
        if !media::has_image_extension(&source) {
            return Ok(Vec::new());
        }
        self.decoder.exif(media::read_file(&source)?)
    }

    /// Like [`Library::item_exif`], for an item of an open protected zone: the decrypted bytes stay in memory.
    pub fn zone_item_exif(&self, kind: crate::model::ZoneKind, id: &str, sealer: &dyn crate::sealer::Sealer) -> Result<Vec<laniakea_worker::ExifEntry>> {
        if Self::not_there(self.with_zone(kind, |conn| Self::kind_of(conn, id)))? != ItemKind::Image {
            return Ok(Vec::new());
        }
        let (plain, _) = self.zone_item_file(kind, id, sealer)?;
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
        let sql = "UPDATE items SET width = ?1, height = ?2, duration = ?3 WHERE id = ?4 AND kind = 'video'";
        let changed = self.with_item(id, |conn| Ok(conn.execute(sql, rusqlite::params![width, height, duration_ms as i64, id])?))?;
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
        let sql = "UPDATE items SET duration = ?1 WHERE id = ?2 AND kind = 'audio'";
        let changed = self.with_item(id, |conn| Ok(conn.execute(sql, rusqlite::params![duration_ms as i64, id])?))?;
        if changed == 0 { Err(Error::NotFound) } else { Ok(()) }
    }

    /// Replaces a video's thumbnail with a frame the player drew. The picture is decoded and drawn again by
    /// the media worker, so what is stored is never the bytes that arrived. The thumbnail it replaces is kept
    /// aside until [`Library::restore_thumbnail`] or the next replacement.
    pub fn set_item_thumbnail(&self, id: &str, frame: Vec<u8>, sealer: &dyn Sealer) -> Result<()> {
        let zone = self.require_video(id)?;
        let (_, data) = self.decoder.thumbnail(frame, media::THUMB_EDGE)?;
        if zone != ZoneKind::Public {
            let replaced = match self.read_thumb(zone, id, sealer) {
                Err(Error::Io(ErrorKind::NotFound)) => Vec::new(),
                found => found?,
            };
            self.write_thumb(zone, id, &data, sealer)?;
            let sql = "INSERT INTO extras (item_id, prev_thumb) VALUES (?1, ?2) ON CONFLICT(item_id) DO UPDATE SET prev_thumb = ?2";
            return self.with_zone(zone, |conn| Ok(conn.execute(sql, rusqlite::params![id, replaced]).map(drop)?));
        }
        let dest = self.layout.thumb_path(id);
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
    pub fn restore_thumbnail(&self, id: &str, sealer: &dyn Sealer) -> Result<()> {
        let zone = self.require_video(id)?;
        if zone != ZoneKind::Public {
            let sql = "SELECT prev_thumb FROM extras WHERE item_id = ?1 AND prev_thumb IS NOT NULL";
            let replaced: Vec<u8> = self.with_zone(zone, |conn| Ok(conn.query_row(sql, [id], |r| r.get(0))?))?;
            if replaced.is_empty() {
                std::fs::remove_file(self.layout.zone_thumb(&self.zone_dir_name(zone)?, id))?;
            } else {
                self.write_thumb(zone, id, &replaced, sealer)?;
            }
            return self.with_zone(zone, |conn| Ok(conn.execute("UPDATE extras SET prev_thumb = NULL WHERE item_id = ?1", [id]).map(drop)?));
        }
        let dest = self.layout.thumb_path(id);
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

    /// The zone of a video. Anything else is refused.
    fn require_video(&self, id: &str) -> Result<ZoneKind> {
        if !ids::is_valid_id(id) || id == PUBLIC_ROOT {
            return Err(Error::NotFound);
        }
        match self.with_item(id, |conn| Self::kind_of(conn, id))? {
            ItemKind::Video => Ok(self.zone_of_item(id)),
            _ => Err(Error::Unsupported),
        }
    }
}
