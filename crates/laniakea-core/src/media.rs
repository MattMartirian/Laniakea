//! Reading images: size probing and thumbnails.
//!
//! Decoding uses the `image` crate (pure Rust) with explicit limits, so a
//! hostile file cannot ask for unbounded memory. Today this runs inside the
//! service process; once zone keys live there too, decoding moves to a worker
//! process without keys (OD-17).

use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Write};
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};

use crate::error::{Error, Result};

/// Longest side of a thumbnail, in pixels. Big enough for wide grid cards.
pub const THUMB_EDGE: u32 = 640;
const JPEG_QUALITY: u8 = 82;
const MAX_EDGE: u32 = 40_000;
const MAX_ALLOC: u64 = 768 * 1024 * 1024;

const FORMATS: &[ImageFormat] = &[
    ImageFormat::Jpeg,
    ImageFormat::Png,
    ImageFormat::Gif,
    ImageFormat::WebP,
    ImageFormat::Bmp,
    ImageFormat::Tiff,
];

/// File extensions worth trying to import as images.
pub fn has_image_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .and_then(ImageFormat::from_extension)
        .is_some_and(|f| FORMATS.contains(&f))
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(MAX_ALLOC);
    limits
}

fn reader(path: &Path) -> Result<ImageReader<BufReader<File>>> {
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
    // Trust the content, not the extension, and only formats we ship.
    match reader.format() {
        Some(format) if FORMATS.contains(&format) => {}
        _ => return Err(Error::Unsupported),
    }
    reader.limits(limits());
    Ok(reader)
}

fn swaps_sides(orientation: Orientation) -> bool {
    matches!(
        orientation,
        Orientation::Rotate90 | Orientation::Rotate270 | Orientation::Rotate90FlipH | Orientation::Rotate270FlipH
    )
}

/// Width and height as the image is meant to be seen (EXIF orientation
/// applied), read from the header only.
pub fn probe(path: &Path) -> Result<(u32, u32)> {
    let mut decoder = reader(path)?.into_decoder()?;
    let (w, h) = decoder.dimensions();
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    if w == 0 || h == 0 {
        return Err(Error::Unsupported);
    }
    Ok(if swaps_sides(orientation) { (h, w) } else { (w, h) })
}

/// Content type of a stored thumbnail, from its first bytes.
pub fn thumb_mime(head: &[u8]) -> &'static str {
    if head.starts_with(b"\x89PNG") { "image/png" } else { "image/jpeg" }
}

/// Decodes `source`, scales it to fit `THUMB_EDGE` and writes it to `dest`:
/// JPEG, or PNG when the image has transparency. Written to a temporary name
/// first, so a crash never leaves half a thumbnail behind.
pub fn write_thumbnail(source: &Path, dest: &Path) -> Result<()> {
    let mut decoder = reader(source)?.into_decoder()?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    let thumb = image.thumbnail(THUMB_EDGE, THUMB_EDGE);

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    // Unique per call: two requests may render the same thumbnail at once.
    let partial = dest.with_extension(format!("{}.part", crate::ids::new_id()));
    let written = (|| -> Result<()> {
        let mut out = BufWriter::new(File::create(&partial)?);
        if thumb.color().has_alpha() {
            thumb.to_rgba8().write_to(&mut out, ImageFormat::Png)?;
        } else {
            JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY).encode_image(&thumb.to_rgb8())?;
        }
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
