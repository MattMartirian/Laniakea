//! Decoding one image from memory, with explicit limits so a hostile file
//! cannot ask for unbounded memory. Same rules the service used before the
//! worker existed (`laniakea-core/src/media.rs`); no paths, no files.

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader, Limits};

use crate::Failure;

const MAX_EDGE: u32 = 40_000;
const MAX_ALLOC: u64 = 768 * 1024 * 1024;
const JPEG_QUALITY: u8 = 82;

const FORMATS: &[ImageFormat] = &[
    ImageFormat::Jpeg,
    ImageFormat::Png,
    ImageFormat::Gif,
    ImageFormat::WebP,
    ImageFormat::Bmp,
    ImageFormat::Tiff,
];

fn failure(err: ImageError) -> Failure {
    match err {
        ImageError::Unsupported(_) => Failure::Unsupported,
        ImageError::Limits(_) => Failure::TooBig,
        ImageError::Decoding(_) | ImageError::IoError(_) => Failure::Corrupt,
        _ => Failure::Internal,
    }
}

fn decoder(bytes: &[u8]) -> Result<impl ImageDecoder + '_, Failure> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|_| Failure::Corrupt)?;
    // Trust the content, not a name, and only formats we ship.
    match reader.format() {
        Some(format) if FORMATS.contains(&format) => {}
        _ => return Err(Failure::Unsupported),
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    reader.into_decoder().map_err(failure)
}

fn swaps_sides(orientation: Orientation) -> bool {
    matches!(
        orientation,
        Orientation::Rotate90 | Orientation::Rotate270 | Orientation::Rotate90FlipH | Orientation::Rotate270FlipH
    )
}

/// Width and height as the image is meant to be seen, read from the header only.
pub fn probe(bytes: &[u8]) -> Result<(u32, u32), Failure> {
    let mut decoder = decoder(bytes)?;
    let (w, h) = decoder.dimensions();
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    if w == 0 || h == 0 {
        return Err(Failure::Unsupported);
    }
    Ok(if swaps_sides(orientation) { (h, w) } else { (w, h) })
}

/// A thumbnail that fits `max_edge`: JPEG, or PNG when the image has transparency.
/// Returns its size, content type and bytes.
pub fn thumbnail(bytes: &[u8], max_edge: u32) -> Result<(u32, u32, &'static str, Vec<u8>), Failure> {
    let mut decoder = decoder(bytes)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).map_err(failure)?;
    image.apply_orientation(orientation);
    let edge = max_edge.clamp(16, 4096);
    let thumb = image.thumbnail(edge, edge);
    let mut out = Vec::new();
    let mime = if thumb.color().has_alpha() {
        thumb.to_rgba8().write_to(&mut Cursor::new(&mut out), ImageFormat::Png).map_err(failure)?;
        "image/png"
    } else {
        JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY).encode_image(&thumb.to_rgb8()).map_err(failure)?;
        "image/jpeg"
    };
    Ok((thumb.width(), thumb.height(), mime, out))
}
