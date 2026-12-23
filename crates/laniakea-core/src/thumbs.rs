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
            // A video has no thumbnail until the player supplies a frame: nothing here decodes video.
            if media::has_video_extension(&source) {
                return Err(Error::NotFound);
            }
            let (_, data) = self.decoder.thumbnail(media::read_file(&source)?, media::THUMB_EDGE)?;
            media::store_thumbnail(&dest, &data)?;
        }
        let mut head = [0u8; 8];
        let n = File::open(&dest)?.read(&mut head)?;
        Ok((dest, media::thumb_mime(&head[..n])))
    }
}
