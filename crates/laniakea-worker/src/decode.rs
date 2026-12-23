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
    ImageFormat::Ico,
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

/// The most rows and the longest text of one: a hostile file must not make a long answer.
const MAX_EXIF_ENTRIES: usize = 40;
const MAX_EXIF_TEXT: usize = 160;

fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(MAX_EXIF_TEXT).collect::<String>().trim().to_owned()
}

fn degrees(field: Option<&exif::Field>, reference: Option<&exif::Field>, negative: char) -> Option<f64> {
    let exif::Value::Rational(parts) = &field?.value else { return None };
    if parts.len() < 3 {
        return None;
    }
    let value = parts[0].to_f64() + parts[1].to_f64() / 60.0 + parts[2].to_f64() / 3600.0;
    let reference = reference.map(|f| f.display_value().to_string()).unwrap_or_default();
    let value = if reference.trim_matches('"').starts_with(negative) { -value } else { value };
    (value.is_finite() && value.abs() <= 180.0).then_some(value)
}

/// The camera and shooting data of a photo, as rows of text. Only a fixed set of tags is read, and nothing
/// from the file is passed on untouched. A file with no Exif data (or a format that carries none) gives none.
pub fn exif(bytes: &[u8]) -> Result<Vec<crate::ExifEntry>, Failure> {
    use exif::{In, Tag};
    let Ok(data) = exif::Reader::new().read_from_container(&mut Cursor::new(bytes)) else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    let tags: [(&str, Tag); 14] = [
        ("make", Tag::Make),
        ("model", Tag::Model),
        ("lens", Tag::LensModel),
        ("taken", Tag::DateTimeOriginal),
        ("exposure", Tag::ExposureTime),
        ("aperture", Tag::FNumber),
        ("iso", Tag::PhotographicSensitivity),
        ("focal", Tag::FocalLength),
        ("focal35", Tag::FocalLengthIn35mmFilm),
        ("flash", Tag::Flash),
        ("software", Tag::Software),
        ("orientation", Tag::Orientation),
        ("colorSpace", Tag::ColorSpace),
        ("whiteBalance", Tag::WhiteBalance),
    ];
    for (key, tag) in tags {
        if let Some(field) = data.get_field(tag, In::PRIMARY) {
            let value = clean(&field.display_value().with_unit(&data).to_string().replace('"', ""));
            if !value.is_empty() {
                out.push(crate::ExifEntry { key: key.to_owned(), value });
            }
        }
    }
    let lat = degrees(data.get_field(Tag::GPSLatitude, In::PRIMARY), data.get_field(Tag::GPSLatitudeRef, In::PRIMARY), 'S');
    let lon = degrees(data.get_field(Tag::GPSLongitude, In::PRIMARY), data.get_field(Tag::GPSLongitudeRef, In::PRIMARY), 'W');
    if let (Some(lat), Some(lon)) = (lat, lon) {
        out.push(crate::ExifEntry { key: "gps".to_owned(), value: format!("{lat:.5}, {lon:.5}") });
    }
    out.truncate(MAX_EXIF_ENTRIES);
    Ok(out)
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

#[cfg(test)]
mod exif_tests {
    use super::*;
    use exif::experimental::Writer;
    use exif::{Field, In, Rational, Tag, Value};

    fn tiff(fields: &[Field]) -> Vec<u8> {
        let mut writer = Writer::new();
        for field in fields {
            writer.push_field(field);
        }
        let mut out = Cursor::new(Vec::new());
        writer.write(&mut out, false).unwrap();
        out.into_inner()
    }

    fn field(tag: Tag, value: Value) -> Field {
        Field { tag, ifd_num: In::PRIMARY, value }
    }

    #[test]
    fn the_camera_data_and_the_place_are_read_and_nothing_else() {
        let bytes = tiff(&[
            field(Tag::Make, Value::Ascii(vec![b"Acme".to_vec()])),
            field(Tag::Model, Value::Ascii(vec![b"Cam\x01 9".to_vec()])),
            field(Tag::GPSLatitudeRef, Value::Ascii(vec![b"S".to_vec()])),
            field(Tag::GPSLatitude, Value::Rational(vec![Rational { num: 34, denom: 1 }, Rational { num: 30, denom: 1 }, Rational { num: 0, denom: 1 }])),
            field(Tag::GPSLongitudeRef, Value::Ascii(vec![b"E".to_vec()])),
            field(Tag::GPSLongitude, Value::Rational(vec![Rational { num: 58, denom: 1 }, Rational { num: 0, denom: 1 }, Rational { num: 0, denom: 1 }])),
            field(Tag::UserComment, Value::Undefined(b"private note".to_vec(), 0)),
        ]);
        let entries = exif(&bytes).unwrap();
        let get = |key: &str| entries.iter().find(|e| e.key == key).map(|e| e.value.as_str());
        assert_eq!(get("make"), Some("Acme"));
        // A control character never gets through as one: it is written out as text or dropped.
        assert!(get("model").is_some_and(|m| m.starts_with("Cam") && !m.chars().any(char::is_control)));
        assert_eq!(get("gps"), Some("-34.50000, 58.00000"));
        // A tag outside the fixed set is not passed on.
        assert!(entries.iter().all(|e| !e.value.contains("private note")));
    }

    #[test]
    fn a_file_with_no_exif_or_not_a_photo_gives_an_empty_list() {
        assert!(exif(b"").unwrap().is_empty());
        assert!(exif(b"not an image at all").unwrap().is_empty());
        assert!(exif(&[0xff, 0xd8, 0xff, 0xe0, 0, 0]).unwrap().is_empty());
    }
}
