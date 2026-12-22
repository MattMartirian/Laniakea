//! Image files on disk. Decoding itself happens in the media worker
//! (`decoder.rs`); this module only decides what to try and moves bytes.

use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::Path;

use crate::error::{Error, Result};

/// Longest side of a thumbnail, in pixels. Big enough for wide grid cards.
pub const THUMB_EDGE: u32 = 640;

/// The most a file may weigh for the worker to look at it (its own cap, as a limit before reading).
const MAX_FILE: u64 = laniakea_worker::MAX_REQUEST_PAYLOAD;

/// Extensions of the image formats the worker decodes.
const EXTENSIONS: &[&str] = &["jpg", "jpeg", "jpe", "jfif", "png", "gif", "webp", "bmp", "tif", "tiff"];

/// File extensions worth trying to import as images.
pub fn has_image_extension(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// The whole file, for the worker; refused when it is too big to hand over.
pub fn read_file(path: &Path) -> Result<Vec<u8>> {
    let file = File::open(path)?;
    if file.metadata()?.len() > MAX_FILE {
        return Err(Error::Unsupported);
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(Error::Unsupported);
    }
    Ok(bytes)
}

/// Content type of a stored thumbnail, from its first bytes.
pub fn thumb_mime(head: &[u8]) -> &'static str {
    if head.starts_with(b"\x89PNG") { "image/png" } else { "image/jpeg" }
}

/// Writes a thumbnail to `dest` through a temporary name first, so a crash
/// never leaves half a thumbnail behind.
pub fn store_thumbnail(dest: &Path, data: &[u8]) -> Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    // Unique per call: two requests may render the same thumbnail at once.
    let partial = dest.with_extension(format!("{}.part", crate::ids::new_id()));
    let written = (|| -> Result<()> {
        let mut out = BufWriter::new(File::create(&partial)?);
        out.write_all(data)?;
        out.flush()?;
        drop(out);
        fs::rename(&partial, dest)?;
        Ok(())
    })();
    if written.is_err() {
        let _ = fs::remove_file(&partial);
    }
    written
}
