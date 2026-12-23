//! What the worker learns from a song: its tags, its properties, a waveform and a spectrogram, and the
//! picture embedded in it. Everything here parses untrusted bytes, which is why it lives in this process
//! and not in the service. Nothing returned is the file's own bytes: text is cleaned and cut, the cover is
//! decoded and drawn again, the waveform and spectrogram are numbers made here.

use std::f32::consts::PI;
use std::io::Cursor;

use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::picture::PictureType;
use lofty::probe::Probe;
use lofty::tag::{ItemKey, ItemValue};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::formats::FormatOptions;
use symphonia::core::formats::TrackType;
use symphonia::core::formats::probe::Hint;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

use crate::{AudioInfo, AudioTag, Failure, PEAK_COUNT, SPECTRUM_BANDS, SPECTRUM_COLS, Spectrogram};

/// Most tag lines, and longest value, passed on: a hostile file cannot fill the answer with text.
const MAX_TAGS: usize = 200;
const MAX_VALUE: usize = 400;
/// A song longer than this is not decoded for the waveform (about 2.5 hours at 44.1 kHz): the answer would take
/// longer than the worker is given.
const MAX_FRAMES: u64 = 400_000_000;
/// Samples per spectrogram column's window (a power of two).
const WINDOW: usize = 2048;
/// Frames per step of the loudness measure, before it is brought down to `PEAK_COUNT` values.
const CHUNK: usize = 1024;

fn clean(text: &str) -> String {
    let mut out: String = text.chars().filter(|c| !c.is_control()).take(MAX_VALUE).collect();
    out.truncate(out.trim_end().len());
    out
}

/// The short name the viewer uses for a tag it shows by default, and the words for the rest.
fn name_of(key: ItemKey) -> (String, bool) {
    let common = match key {
        ItemKey::TrackTitle => "title",
        ItemKey::TrackArtist => "artist",
        ItemKey::AlbumTitle => "album",
        ItemKey::AlbumArtist => "album_artist",
        ItemKey::Year | ItemKey::RecordingDate => "year",
        ItemKey::Genre => "genre",
        ItemKey::TrackNumber => "track",
        ItemKey::DiscNumber => "disc",
        _ => return (format!("{key:?}"), false),
    };
    (common.to_owned(), true)
}

fn format_name(kind: FileType) -> String {
    format!("{kind:?}").to_ascii_lowercase()
}

/// Everything about a song in one pass. A file that tags cannot read is `corrupt`.
pub fn info(bytes: &[u8]) -> Result<AudioInfo, Failure> {
    let tagged = Probe::new(Cursor::new(bytes)).guess_file_type().map_err(|_| Failure::Corrupt)?.read().map_err(|_| Failure::Corrupt)?;
    let props = tagged.properties();
    let duration_ms = u64::try_from(props.duration().as_millis()).ok().filter(|ms| *ms > 0);
    let mut out = AudioInfo {
        duration_ms,
        sample_rate: props.sample_rate(),
        channels: props.channels(),
        bitrate_kbps: props.audio_bitrate(),
        bit_depth: props.bit_depth(),
        format: format_name(tagged.file_type()),
        ..AudioInfo::default()
    };
    for tag in tagged.tags() {
        out.has_cover |= tag.pictures().iter().next().is_some();
        for item in tag.items() {
            let ItemValue::Text(text) = item.value() else { continue };
            let value = clean(text);
            if value.is_empty() || out.tags.len() >= MAX_TAGS {
                continue;
            }
            let (key, common) = name_of(item.key());
            // The first tag to say it wins: a file with two tag formats lists each line once.
            if !out.tags.iter().any(|t| t.key == key && t.value == value) {
                out.tags.push(AudioTag { key, value, common });
            }
        }
    }
    if let (Some(ms), Some(rate)) = (out.duration_ms, out.sample_rate) {
        analyse(bytes, ms * u64::from(rate) / 1000, &mut out);
    } else {
        analyse(bytes, 0, &mut out);
    }
    Ok(out)
}

/// The embedded picture as a thumbnail: the front cover when there is one, else the first picture.
pub fn cover(bytes: &[u8], max_edge: u32) -> Result<(u32, u32, &'static str, Vec<u8>), Failure> {
    let tagged = Probe::new(Cursor::new(bytes)).guess_file_type().map_err(|_| Failure::Corrupt)?.read().map_err(|_| Failure::Corrupt)?;
    let pictures: Vec<_> = tagged.tags().iter().flat_map(|t| t.pictures().iter()).collect();
    let picture = pictures.iter().find(|p| p.pic_type() == PictureType::CoverFront).or_else(|| pictures.first()).ok_or(Failure::Unsupported)?;
    crate::decode::thumbnail(picture.data(), max_edge)
}

/// Fills in the waveform and the spectrogram. When the song cannot be decoded (an Opus file, a broken one),
/// they stay empty and the rest of the answer still stands.
fn analyse(bytes: &[u8], expected_frames: u64, out: &mut AudioInfo) {
    if expected_frames > MAX_FRAMES {
        return;
    }
    let mss = MediaSourceStream::new(Box::new(Cursor::new(bytes.to_vec())), Default::default());
    let Ok(mut format) = symphonia::default::get_probe().probe(&Hint::new(), mss, FormatOptions::default(), MetadataOptions::default()) else {
        return;
    };
    let Some(track) = format.default_track(TrackType::Audio) else { return };
    let Some(params) = track.codec_params.as_ref().and_then(|p| p.audio()) else { return };
    let Ok(mut decoder) = symphonia::default::get_codecs().make_audio_decoder(params, &AudioDecoderOptions::default()) else { return };
    let track_id = track.id;
    let rate = params.sample_rate.unwrap_or(44_100) as f32;

    let total = if expected_frames > 0 { expected_frames } else { track.num_frames.unwrap_or(0) };
    let mut spectrum = Spectrum::new(total, rate);
    let mut chunks: Vec<f32> = Vec::new();
    let (mut chunk_peak, mut chunk_len) = (0f32, 0usize);
    let mut position = 0u64;
    let mut samples: Vec<f32> = Vec::new();

    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id != track_id {
            continue;
        }
        let Ok(buffer) = decoder.decode(&packet) else { continue };
        let channels = buffer.spec().channels().count().max(1);
        samples.resize(buffer.samples_interleaved(), 0.0);
        buffer.copy_to_slice_interleaved(&mut samples);
        for frame in samples.chunks_exact(channels) {
            let mono = frame.iter().sum::<f32>() / channels as f32;
            chunk_peak = chunk_peak.max(frame.iter().fold(0f32, |m, s| m.max(s.abs())));
            chunk_len += 1;
            if chunk_len == CHUNK {
                chunks.push(chunk_peak);
                (chunk_peak, chunk_len) = (0.0, 0);
            }
            spectrum.feed(position, mono);
            position += 1;
        }
        if position > MAX_FRAMES {
            return;
        }
    }
    if chunk_len > 0 {
        chunks.push(chunk_peak);
    }
    out.peaks = bucket(&chunks);
    out.spectrogram = spectrum.finish();
}

/// `PEAK_COUNT` values from the loudness steps, 0 to 255, scaled so the loudest is full height. The square root
/// keeps quiet passages visible.
fn bucket(chunks: &[f32]) -> Vec<u8> {
    let loudest = chunks.iter().copied().fold(0f32, f32::max);
    if chunks.is_empty() || loudest <= 0.0 {
        return Vec::new();
    }
    (0..PEAK_COUNT)
        .map(|i| {
            let from = i * chunks.len() / PEAK_COUNT;
            let to = ((i + 1) * chunks.len() / PEAK_COUNT).max(from + 1).min(chunks.len());
            let peak = chunks[from.min(chunks.len() - 1)..to].iter().copied().fold(0f32, f32::max);
            ((peak / loudest).sqrt() * 255.0).round().clamp(0.0, 255.0) as u8
        })
        .collect()
}

/// Builds the spectrogram while the song streams past: for each of the columns spread over the song, one
/// window of samples is taken and turned into band strengths.
struct Spectrum {
    starts: Vec<u64>,
    next: usize,
    window: Vec<f32>,
    collecting: bool,
    data: Vec<u8>,
    edges: Vec<usize>,
    hann: Vec<f32>,
}

impl Spectrum {
    fn new(total: u64, rate: f32) -> Self {
        // One window needs `WINDOW` samples in a row, so a short song gets fewer columns, and a clip too short for
        // a handful of them has no spectrogram.
        let cols = ((total / WINDOW as u64) as usize).min(SPECTRUM_COLS);
        let starts = if cols >= 8 {
            let span = total - WINDOW as u64;
            (0..cols).map(|c| span * c as u64 / cols as u64).collect()
        } else {
            Vec::new()
        };
        // Band edges, spread evenly on a logarithmic scale from 40 Hz up to 16 kHz (or the top of the song).
        let top = 16_000f32.min(rate / 2.0 * 0.95);
        let bin = |hz: f32| ((hz / rate * WINDOW as f32).round() as usize).clamp(1, WINDOW / 2);
        let edges = (0..=SPECTRUM_BANDS).map(|b| bin(40.0 * (top / 40.0).powf(b as f32 / SPECTRUM_BANDS as f32))).collect();
        let hann = (0..WINDOW).map(|n| 0.5 - 0.5 * (2.0 * PI * n as f32 / (WINDOW - 1) as f32).cos()).collect();
        Spectrum { starts, next: 0, window: Vec::with_capacity(WINDOW), collecting: false, data: Vec::new(), edges, hann }
    }

    fn feed(&mut self, position: u64, sample: f32) {
        if self.next >= self.starts.len() {
            return;
        }
        if !self.collecting && position >= self.starts[self.next] {
            self.collecting = true;
        }
        if !self.collecting {
            return;
        }
        self.window.push(sample);
        if self.window.len() == WINDOW {
            self.column();
            self.window.clear();
            self.collecting = false;
            self.next += 1;
        }
    }

    fn column(&mut self) {
        let mut re: Vec<f32> = self.window.iter().zip(&self.hann).map(|(s, w)| s * w).collect();
        let mut im = vec![0f32; WINDOW];
        fft(&mut re, &mut im);
        // A full-scale sine gives a magnitude of about WINDOW / 4 with this window.
        let scale = WINDOW as f32 / 4.0;
        for band in 0..SPECTRUM_BANDS {
            let (from, to) = (self.edges[band], self.edges[band + 1].max(self.edges[band] + 1));
            let to = to.min(WINDOW / 2);
            let from = from.min(to - 1);
            let strongest = (from..to).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt()).fold(0f32, f32::max);
            let db = 20.0 * (strongest / scale + 1e-6).log10();
            self.data.push(((db + 80.0) / 80.0 * 255.0).round().clamp(0.0, 255.0) as u8);
        }
    }

    fn finish(self) -> Option<Spectrogram> {
        let cols = self.data.len() / SPECTRUM_BANDS;
        // A song that ended before every column was taken (a wrong length in its header) still gets what was read.
        (cols > 0).then(|| Spectrogram { cols: cols as u16, bands: SPECTRUM_BANDS as u16, data: self.data })
    }
}

/// In-place radix-2 FFT of `re` and `im` (their length is a power of two).
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let angle = -2.0 * PI / len as f32;
        let (wr, wi) = (angle.cos(), angle.sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1f32, 0f32);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                (cr, ci) = (cr * wr - ci * wi, cr * wi + ci * wr);
            }
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mono 16-bit WAV of a sine wave, with a title in an INFO chunk.
    fn wav(seconds: u32, hz: f32, rate: u32) -> Vec<u8> {
        let frames = rate * seconds;
        let mut data = Vec::new();
        for i in 0..frames {
            let s = (2.0 * PI * hz * i as f32 / rate as f32).sin() * 0.8;
            data.extend_from_slice(&((s * 32767.0) as i16).to_le_bytes());
        }
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&[1, 0, 1, 0]);
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * 2).to_le_bytes());
        out.extend_from_slice(&[2, 0, 16, 0]);
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&data);
        out
    }

    #[test]
    fn a_wav_gives_its_properties_a_waveform_and_a_spectrogram_with_the_tone_in_the_right_band() {
        let info = info(&wav(8, 1000.0, 22_050)).unwrap();
        assert_eq!(info.format, "wav");
        assert_eq!((info.sample_rate, info.channels), (Some(22_050), Some(1)));
        assert!(info.duration_ms.is_some_and(|ms| (7_900..=8_100).contains(&ms)));
        assert_eq!(info.peaks.len(), PEAK_COUNT);
        assert!(info.peaks.iter().all(|p| *p > 200), "a steady tone is loud all along");
        let spectrogram = info.spectrogram.expect("a decodable song has a spectrogram");
        assert_eq!(spectrogram.bands as usize, SPECTRUM_BANDS);
        assert!((80..=SPECTRUM_COLS).contains(&(spectrogram.cols as usize)), "cols {}", spectrogram.cols);
        // The strongest band of the first column sits near 1 kHz: about 40 * (400)^(b/64) = 1000 → b = 35.
        let column = &spectrogram.data[..SPECTRUM_BANDS];
        let strongest = column.iter().enumerate().max_by_key(|(_, v)| **v).unwrap().0;
        assert!((32..=38).contains(&strongest), "band {strongest}");
    }

    #[test]
    fn silence_and_garbage_do_not_crash_and_never_invent_a_waveform() {
        let silent = info(&wav(2, 0.0, 8_000)).unwrap();
        assert!(silent.peaks.is_empty());
        assert!(info(b"not a song at all, just some text").is_err());
        assert!(info(&[]).is_err());
        // A header that promises more than the file holds is refused or read as far as it goes, never a crash.
        let mut cut = wav(4, 440.0, 22_050);
        cut.truncate(cut.len() / 2);
        let _ = info(&cut);
    }

    #[test]
    fn a_song_without_a_picture_has_no_cover() {
        assert!(matches!(cover(&wav(1, 440.0, 8_000), 64), Err(Failure::Unsupported)));
    }

    #[test]
    fn the_fft_finds_a_pure_tone_in_its_bin() {
        let n = 256;
        let mut re: Vec<f32> = (0..n).map(|i| (2.0 * PI * 16.0 * i as f32 / n as f32).sin()).collect();
        let mut im = vec![0f32; n];
        fft(&mut re, &mut im);
        let strongest = (0..n / 2).max_by(|a, b| (re[*a].hypot(im[*a])).total_cmp(&re[*b].hypot(im[*b]))).unwrap();
        assert_eq!(strongest, 16);
    }
}
