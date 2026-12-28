//! Image files on disk. Decoding itself happens in the media worker
//! (`decoder.rs`); this module only decides what to try and moves bytes.

use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::Path;

use crate::decoder::Decoder;
use crate::error::{Error, Result};
use crate::model::ItemKind;

/// Longest side of the picture drawn for an image the browser cannot show (the worker clamps it to 4096).
pub const PREVIEW_EDGE: u32 = 4096;

/// Longest side of a thumbnail, in pixels. Big enough for wide grid cards.
pub const THUMB_EDGE: u32 = 640;

/// The most a file may weigh for the worker to look at it (its own cap, as a limit before reading).
pub(crate) const MAX_FILE: u64 = laniakea_worker::MAX_REQUEST_PAYLOAD;

/// Extensions of the image formats the worker decodes.
const EXTENSIONS: &[&str] = &["jpg", "jpeg", "jpe", "jfif", "png", "gif", "webp", "bmp", "tif", "tiff", "ico"];

/// File extensions worth trying to import as images.
pub fn has_image_extension(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Extensions of the video files a player in the app may be able to show.
const VIDEO_EXTENSIONS: &[&str] = &["mp4", "m4v", "mov", "webm", "ogv", "mkv", "3gp"];

pub fn has_video_extension(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| VIDEO_EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Extensions of the audio files a player in the app may be able to play.
const AUDIO_EXTENSIONS: &[&str] = &["mp3", "wav", "flac", "ogg", "oga", "opus", "m4a", "aac"];

pub fn has_audio_extension(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| AUDIO_EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Side of the square an audio file is laid out with: it has no picture of its own.
pub const AUDIO_PLACEHOLDER_SIZE: (u32, u32) = (640, 640);

/// Content type of an audio file from its extension and first bytes. Nothing inside the container is read
/// here: the player does that, so no untrusted audio is parsed by this process. The extension only picks
/// between formats that share a signature (an `.ogg` is audio, an `.ogv` is video; an `.m4a` is audio).
pub fn sniff_audio(path: &Path, head: &[u8]) -> Option<&'static str> {
    if !has_audio_extension(path) {
        return None;
    }
    Some(match head {
        [b'I', b'D', b'3', ..] => "audio/mpeg",
        [b'f', b'L', b'a', b'C', ..] => "audio/flac",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'A', b'V', b'E', ..] => "audio/wav",
        [b'O', b'g', b'g', b'S', ..] => "audio/ogg",
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => "audio/mp4",
        // A frame header: eleven set bits, then the version, the layer and the rest. Layer `00` is ADTS (AAC).
        [0xff, b, ..] if b & 0xe0 == 0xe0 => {
            if b & 0x06 == 0 {
                "audio/aac"
            } else {
                "audio/mpeg"
            }
        }
        _ => return None,
    })
}

/// Width and height a video is laid out with until the player has seen the real ones.
pub const VIDEO_PLACEHOLDER_SIZE: (u32, u32) = (1280, 720);

/// Content type of a video from its first bytes. Nothing inside the container is read here: that is left to
/// the player, so no untrusted video is parsed by this process.
pub fn sniff_video(head: &[u8]) -> Option<&'static str> {
    Some(match head {
        // ISO base media: a box named `ftyp` right after its 4-byte size. `qt  ` is QuickTime.
        [_, _, _, _, b'f', b't', b'y', b'p', b'q', b't', b' ', b' ', ..] => "video/quicktime",
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => "video/mp4",
        // EBML header: WebM (and Matroska, which the player may or may not accept).
        [0x1a, 0x45, 0xdf, 0xa3, ..] => "video/webm",
        [b'O', b'g', b'g', b'S', ..] => "video/ogg",
        _ => return None,
    })
}

/// Side of the square a file with no picture is laid out with.
pub const FILE_PLACEHOLDER_SIZE: (u32, u32) = (640, 640);

/// Whether a file is a song or a video, from its extension and first bytes.
pub fn sniff_timed(path: &Path) -> Result<Option<ItemKind>> {
    if !has_audio_extension(path) && !has_video_extension(path) {
        return Ok(None);
    }
    let head = read_head(path)?;
    if sniff_audio(path, &head).is_some() {
        return Ok(Some(ItemKind::Audio));
    }
    Ok((has_video_extension(path) && sniff_video(&head).is_some()).then_some(ItemKind::Video))
}

/// The kind and size of the picture in `bytes`, by what the worker can read of it. A picture it cannot read is a
/// plain file: it is kept, only not shown. A worker that is not there is an error, not a verdict on the file.
pub fn classify_picture(path: &Path, bytes: Vec<u8>, decoder: &dyn Decoder) -> Result<(ItemKind, (u32, u32))> {
    if !has_image_extension(path) {
        return Ok((ItemKind::File, FILE_PLACEHOLDER_SIZE));
    }
    match decoder.probe(bytes) {
        Ok(size) => Ok((ItemKind::Image, size)),
        Err(Error::Unsupported | Error::Image | Error::NotProcessable) => Ok((ItemKind::File, FILE_PLACEHOLDER_SIZE)),
        Err(err) => Err(err),
    }
}

/// What a file on disk is, and the size it is laid out with. Audio and video are not decoded here: theirs is a
/// placeholder until the player has seen the file.
pub fn classify(path: &Path, decoder: &dyn Decoder) -> Result<(ItemKind, (u32, u32))> {
    match sniff_timed(path)? {
        Some(ItemKind::Audio) => return Ok((ItemKind::Audio, AUDIO_PLACEHOLDER_SIZE)),
        Some(kind) => return Ok((kind, VIDEO_PLACEHOLDER_SIZE)),
        None => {}
    }
    if !has_image_extension(path) {
        return Ok((ItemKind::File, FILE_PLACEHOLDER_SIZE));
    }
    match read_file(path) {
        Ok(bytes) => classify_picture(path, bytes, decoder),
        // Too big for the worker to look at.
        Err(Error::Unsupported) => Ok((ItemKind::File, FILE_PLACEHOLDER_SIZE)),
        Err(err) => Err(err),
    }
}

/// The first bytes of a file, for a signature check.
pub fn read_head(path: &Path) -> Result<Vec<u8>> {
    let mut head = Vec::with_capacity(16);
    File::open(path)?.take(16).read_to_end(&mut head)?;
    Ok(head)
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

#[cfg(test)]
mod audio_tests {
    use super::*;

    fn mime(name: &str, head: &[u8]) -> Option<&'static str> {
        sniff_audio(Path::new(name), head)
    }

    #[test]
    fn every_audio_format_is_told_by_its_first_bytes() {
        assert_eq!(mime("a.mp3", b"ID3\x04\0\0\0\0\0\0"), Some("audio/mpeg"));
        assert_eq!(mime("a.mp3", &[0xff, 0xfb, 0x90, 0x00]), Some("audio/mpeg"));
        assert_eq!(mime("a.aac", &[0xff, 0xf1, 0x50, 0x80]), Some("audio/aac"));
        assert_eq!(mime("a.flac", b"fLaC\0\0\0\x22"), Some("audio/flac"));
        assert_eq!(mime("a.wav", b"RIFF\x24\0\0\0WAVEfmt "), Some("audio/wav"));
        assert_eq!(mime("a.opus", b"OggS\0\x02\0\0"), Some("audio/ogg"));
        assert_eq!(mime("a.m4a", &[0, 0, 0, 0x20, b'f', b't', b'y', b'p', b'M', b'4', b'A', b' ']), Some("audio/mp4"));
    }

    #[test]
    fn a_wrong_extension_or_wrong_bytes_is_not_audio() {
        assert_eq!(mime("a.mp3", b"not audio at all"), None);
        // An Ogg video and an MP4 video keep their own extensions.
        assert_eq!(mime("a.ogv", b"OggS\0\x02\0\0"), None);
        assert_eq!(mime("a.mp4", &[0, 0, 0, 0x18, b'f', b't', b'y', b'p', b'i', b's', b'o', b'm']), None);
        // A WAV extension on a WebP picture.
        assert_eq!(mime("a.wav", b"RIFF\x24\0\0\0WEBPVP8 "), None);
        assert_eq!(mime("a.mp3", &[]), None);
    }
}
