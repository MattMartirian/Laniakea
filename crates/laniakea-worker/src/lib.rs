//! The media worker and its protocol (docs/process-isolation.md).
//!
//! The service sends one file's bytes down the worker's stdin and reads the
//! answer from its stdout. Everything on the wire is a frame:
//!
//! ```text
//! u32 LE header length | header (JSON) | u64 LE payload length | payload (bytes)
//! ```
//!
//! Lengths are checked against hard caps *before* anything is allocated, so a
//! hostile or broken peer cannot make the reader reserve a huge buffer.

#[cfg(feature = "decode")]
pub mod audio;
#[cfg(feature = "client")]
pub mod client;
#[cfg(feature = "decode")]
pub mod decode;
#[cfg(feature = "client")]
pub mod sandbox;

use std::io::{self, Read, Write};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// A header is a few dozen bytes; anything bigger is not ours.
pub const MAX_HEADER: u32 = 16 * 1024;
/// Largest file the service may hand to the worker.
pub const MAX_REQUEST_PAYLOAD: u64 = 512 * 1024 * 1024;
/// Largest answer (a thumbnail) the service accepts back.
pub const MAX_REPLY_PAYLOAD: u64 = 32 * 1024 * 1024;

/// What the service asks for. The file's bytes travel as the payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    /// Size as the image is meant to be seen (orientation applied), from the header only.
    Probe,
    /// A thumbnail whose longest side is at most `max_edge`.
    Thumbnail { max_edge: u32 },
    /// The camera and shooting data of a photo, as a few `ExifEntry` rows in the payload (JSON). An empty list
    /// is a file with none.
    Exif,
    /// What a song says about itself and how it looks: tags, properties, waveform and spectrogram, as an
    /// `AudioInfo` in the payload (JSON).
    AudioInfo,
    /// The picture embedded in a song, drawn again as a thumbnail whose longest side is at most `max_edge`.
    /// A song without one answers `unsupported`.
    AudioCover { max_edge: u32 },
}

/// The worker's answer. A thumbnail's bytes travel as the payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum Reply {
    Probed {
        width: u32,
        height: u32,
    },
    Thumbnail {
        width: u32,
        height: u32,
        mime: String,
    },
    /// The entries travel as the payload.
    Exif,
    /// An `AudioInfo` travels as the payload.
    AudioInfo,
    Failed {
        failure: Failure,
    },
}

/// One line of a photo's metadata, ready to show. `key` names the tag (the interface words it), `value` is text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExifEntry {
    pub key: String,
    pub value: String,
}

/// How many bars of waveform a song gets, and the size of its spectrogram. Small on purpose: the answer is
/// kept and sent whole.
pub const PEAK_COUNT: usize = 1024;
/// Buckets of the whole-song waveform, and the most buckets of the close-up one (a song longer than about 12
/// minutes gets fewer than 40 per second, so the answer stays small).
pub const WAVE_COARSE: usize = 1200;
pub const WAVE_FINE_MAX: usize = 30_000;
pub const SPECTRUM_COLS: usize = 768;
pub const SPECTRUM_BANDS: usize = 128;
/// The range the spectrogram covers: the audible band, cut at the top by the song's own sample rate.
pub const SPECTRUM_MIN_HZ: u32 = 20;
pub const SPECTRUM_MAX_HZ: u32 = 20_000;
/// How far below the loud parts a value of 0 sits, in dB. Typical music spans 60 to 80 dB between its loudest
/// and its faintest audible parts.
pub const SPECTRUM_RANGE_DB: i16 = 75;

/// One line of a song's tags, ready to show. `key` is a short stable name (`title`, `artist`, ...) or the tag's
/// own name; `common` marks the few the viewer shows by default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioTag {
    pub key: String,
    pub value: String,
    pub common: bool,
}

/// How strong each frequency band is over time: `cols` columns, each `bands` values (low to high), 0 to 255.
/// The bands are spread evenly on a log scale from `min_hz` to `max_hz`. A value of 255 is `ceil_db` (the level
/// the loud parts of this song reach, so every song uses its full range) and 0 is `floor_db`, in dB.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spectrogram {
    pub cols: u16,
    pub bands: u16,
    pub min_hz: u32,
    pub max_hz: u32,
    pub floor_db: i16,
    pub ceil_db: i16,
    pub data: Vec<u8>,
}

/// The real shape of a song's signal: for each bucket the lowest and highest sample, so the part above zero and the
/// part below it are measured on their own and are not mirror copies. Both lists hold `[low, high, low, high, ...]`
/// as -127 to 127, scaled so the loudest sample of the whole song reaches 127 (or -127): every song fills the
/// height of the drawing whatever its loudness.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Waveform {
    /// About `WAVE_COARSE` buckets over the whole song, for the small overview.
    pub coarse: Vec<i8>,
    /// Up to `WAVE_FINE_MAX` buckets over the whole song, for the close-up.
    pub fine: Vec<i8>,
}

/// Everything the worker learns from a song in one pass.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AudioInfo {
    pub duration_ms: Option<u64>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u8>,
    pub bitrate_kbps: Option<u32>,
    pub bit_depth: Option<u8>,
    /// The container, as a lowercase word (`mp3`, `flac`, ...).
    pub format: String,
    pub tags: Vec<AudioTag>,
    pub has_cover: bool,
    /// The loudness of the song over time, `PEAK_COUNT` values of 0 to 255; empty when it could not be decoded.
    pub peaks: Vec<u8>,
    pub spectrogram: Option<Spectrogram>,
    /// The real waveform with its lows and highs; `None` when the song could not be decoded.
    pub waveform: Option<Waveform>,
}

/// Why the worker could not do it. The service maps these to its own errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    /// Not an image format we ship.
    Unsupported,
    /// Over the size limits.
    TooBig,
    /// Looks like an image but cannot be decoded.
    Corrupt,
    /// Anything else; never carries file contents or paths.
    Internal,
}

#[derive(Debug, thiserror::Error)]
pub enum ProtocolError {
    #[error("i/o: {0}")]
    Io(#[from] io::Error),
    #[error("header of {0} bytes is over the limit")]
    HeaderTooBig(u32),
    #[error("payload of {0} bytes is over the limit")]
    PayloadTooBig(u64),
    #[error("malformed header: {0}")]
    BadHeader(#[from] serde_json::Error),
}

/// Writes one frame. `max_payload` is the cap the reader will enforce.
pub fn write_frame<W: Write>(out: &mut W, header: &impl Serialize, payload: &[u8], max_payload: u64) -> Result<(), ProtocolError> {
    let header = serde_json::to_vec(header)?;
    if header.len() as u64 > u64::from(MAX_HEADER) {
        return Err(ProtocolError::HeaderTooBig(header.len() as u32));
    }
    if payload.len() as u64 > max_payload {
        return Err(ProtocolError::PayloadTooBig(payload.len() as u64));
    }
    out.write_all(&(header.len() as u32).to_le_bytes())?;
    out.write_all(&header)?;
    out.write_all(&(payload.len() as u64).to_le_bytes())?;
    out.write_all(payload)?;
    out.flush()?;
    Ok(())
}

/// Reads one frame. `Ok(None)` is a clean end of input between frames; end of
/// input in the middle of one is an error.
pub fn read_frame<R: Read, T: DeserializeOwned>(input: &mut R, max_payload: u64) -> Result<Option<(T, Vec<u8>)>, ProtocolError> {
    let mut len = [0u8; 4];
    if !read_exact_or_eof(input, &mut len)? {
        return Ok(None);
    }
    let header_len = u32::from_le_bytes(len);
    if header_len > MAX_HEADER {
        return Err(ProtocolError::HeaderTooBig(header_len));
    }
    let mut header = vec![0u8; header_len as usize];
    input.read_exact(&mut header)?;
    let header = serde_json::from_slice(&header)?;

    let mut len = [0u8; 8];
    input.read_exact(&mut len)?;
    let payload_len = u64::from_le_bytes(len);
    if payload_len > max_payload {
        return Err(ProtocolError::PayloadTooBig(payload_len));
    }
    // Read through `take` so a peer that promised more than it sends cannot make us wait past its end.
    let mut payload = Vec::new();
    input.take(payload_len).read_to_end(&mut payload)?;
    if payload.len() as u64 != payload_len {
        return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
    }
    Ok(Some((header, payload)))
}

/// Fills `buf`; false when the input ended before the first byte.
fn read_exact_or_eof<R: Read>(input: &mut R, buf: &mut [u8]) -> io::Result<bool> {
    let mut filled = 0;
    while filled < buf.len() {
        match input.read(&mut buf[filled..])? {
            0 if filled == 0 => return Ok(false),
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            n => filled += n,
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(header: &impl Serialize, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        write_frame(&mut out, header, payload, MAX_REQUEST_PAYLOAD).unwrap();
        out
    }

    #[test]
    fn a_frame_survives_the_round_trip() {
        let bytes = frame(&Request::Thumbnail { max_edge: 640 }, b"file bytes");
        let (request, payload): (Request, _) = read_frame(&mut bytes.as_slice(), MAX_REQUEST_PAYLOAD).unwrap().unwrap();
        assert_eq!(request, Request::Thumbnail { max_edge: 640 });
        assert_eq!(payload, b"file bytes");
    }

    #[test]
    fn replies_round_trip_and_an_empty_payload_is_fine() {
        for reply in [
            Reply::Probed { width: 4, height: 3 },
            Reply::Thumbnail { width: 640, height: 480, mime: "image/jpeg".into() },
            Reply::Failed { failure: Failure::Corrupt },
        ] {
            let bytes = frame(&reply, b"");
            let (back, payload): (Reply, _) = read_frame(&mut bytes.as_slice(), MAX_REPLY_PAYLOAD).unwrap().unwrap();
            assert_eq!(back, reply);
            assert!(payload.is_empty());
        }
    }

    #[test]
    fn frames_follow_each_other_and_the_end_between_them_is_clean() {
        let mut bytes = frame(&Request::Probe, b"one");
        bytes.extend(frame(&Request::Probe, b"two"));
        let mut input = bytes.as_slice();
        let (_, one): (Request, _) = read_frame(&mut input, MAX_REQUEST_PAYLOAD).unwrap().unwrap();
        let (_, two): (Request, _) = read_frame(&mut input, MAX_REQUEST_PAYLOAD).unwrap().unwrap();
        assert_eq!((one.as_slice(), two.as_slice()), (&b"one"[..], &b"two"[..]));
        assert!(read_frame::<_, Request>(&mut input, MAX_REQUEST_PAYLOAD).unwrap().is_none());
    }

    #[test]
    fn a_huge_promised_length_is_refused_before_anything_is_reserved() {
        // Header length of 4 GiB - 1.
        let bytes = u32::MAX.to_le_bytes();
        assert!(matches!(read_frame::<_, Request>(&mut bytes.as_slice(), MAX_REQUEST_PAYLOAD), Err(ProtocolError::HeaderTooBig(_))));
        // A good header, then a payload length of u64::MAX.
        let mut bytes = frame(&Request::Probe, b"");
        let at = bytes.len() - 8;
        bytes[at..].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(matches!(read_frame::<_, Request>(&mut bytes.as_slice(), MAX_REQUEST_PAYLOAD), Err(ProtocolError::PayloadTooBig(_))));
    }

    #[test]
    fn the_writer_obeys_the_same_cap() {
        let mut out = Vec::new();
        let err = write_frame(&mut out, &Request::Probe, &[0u8; 11], 10).unwrap_err();
        assert!(matches!(err, ProtocolError::PayloadTooBig(11)));
    }

    #[test]
    fn truncated_or_malformed_input_is_an_error_not_a_hang() {
        let bytes = frame(&Request::Probe, b"abcdef");
        for cut in [2, 6, bytes.len() - 3] {
            let result = read_frame::<_, Request>(&mut &bytes[..cut], MAX_REQUEST_PAYLOAD);
            assert!(matches!(result, Err(ProtocolError::Io(_))), "cut at {cut}");
        }
        // Valid framing, header that is not a request.
        let bytes = frame(&serde_json::json!({ "op": "delete_everything" }), b"");
        assert!(matches!(read_frame::<_, Request>(&mut bytes.as_slice(), MAX_REQUEST_PAYLOAD), Err(ProtocolError::BadHeader(_))));
    }
}
