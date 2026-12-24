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

use crate::{
    AudioInfo, AudioTag, Failure, PEAK_COUNT, SPECTRUM_BANDS, SPECTRUM_COLS, SPECTRUM_MAX_HZ, SPECTRUM_MIN_HZ, SPECTRUM_RANGE_DB, Spectrogram, WAVE_COARSE,
    WAVE_FINE_MAX, Waveform,
};

/// Most tag lines, and longest value, passed on: a hostile file cannot fill the answer with text.
const MAX_TAGS: usize = 200;
const MAX_VALUE: usize = 400;
/// A song longer than this is not decoded for the waveform (about 2.5 hours at 44.1 kHz): the answer would take
/// longer than the worker is given.
const MAX_FRAMES: u64 = 400_000_000;
/// Samples per spectrogram window (a power of two): 4096 gives about 10 Hz between bins at 44.1 kHz, enough to
/// tell the bass notes apart, and the windows overlap by half.
const WINDOW: usize = 4096;
const HOP: usize = WINDOW / 2;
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
    // The lowest and highest value of each step, on the mono mix, for the real waveform.
    let mut lows: Vec<f32> = Vec::new();
    let mut highs: Vec<f32> = Vec::new();
    let (mut chunk_low, mut chunk_high) = (0f32, 0f32);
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
            chunk_low = chunk_low.min(mono);
            chunk_high = chunk_high.max(mono);
            chunk_len += 1;
            if chunk_len == CHUNK {
                chunks.push(chunk_peak);
                lows.push(chunk_low);
                highs.push(chunk_high);
                (chunk_peak, chunk_len) = (0.0, 0);
                (chunk_low, chunk_high) = (0.0, 0.0);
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
        lows.push(chunk_low);
        highs.push(chunk_high);
    }
    out.peaks = bucket(&chunks);
    out.waveform = waveform(&lows, &highs);
    out.spectrogram = spectrum.finish();
}

/// The real waveform from the lowest and highest value of every step: the song's loudest sample is the full
/// height (127) and zero stays zero, so values never leave -127 to 127 and the wave always fills the drawing.
/// A bucket keeps the lowest low and the highest high of the steps it covers.
fn waveform(lows: &[f32], highs: &[f32]) -> Option<Waveform> {
    let loudest = lows.iter().chain(highs).fold(0f32, |m, v| m.max(v.abs()));
    if lows.is_empty() || loudest <= 0.0 {
        return None;
    }
    let scale = 127.0 / loudest;
    let buckets = |count: usize| -> Vec<i8> {
        let count = count.min(lows.len()).max(1);
        let mut out = Vec::with_capacity(count * 2);
        for i in 0..count {
            let from = i * lows.len() / count;
            let to = ((i + 1) * lows.len() / count).max(from + 1).min(lows.len());
            let low = lows[from..to].iter().copied().fold(0f32, f32::min);
            let high = highs[from..to].iter().copied().fold(0f32, f32::max);
            out.push((low * scale).round().clamp(-127.0, 127.0) as i8);
            out.push((high * scale).round().clamp(-127.0, 127.0) as i8);
        }
        out
    };
    Some(Waveform { coarse: buckets(WAVE_COARSE), fine: buckets(WAVE_FINE_MAX) })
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

/// Builds the spectrogram while the song streams past. Windows follow one another with half overlap through the
/// whole song, each is turned into the strength of `SPECTRUM_BANDS` bands spread on a log scale, and the windows
/// that fall in the same column are averaged (in power). At the end the values are brought into dB and spread over
/// 0 to 255 relative to the loud parts of the song, so a quiet recording and a loud master both fill the range.
struct Spectrum {
    total: u64,
    cols: usize,
    /// Sum of power per (column, band), and how many windows went into each column.
    power: Vec<f32>,
    count: Vec<u32>,
    ring: Vec<f32>,
    /// Position (in frames) of the first sample of the window being filled.
    window_start: u64,
    /// For each band, the (low, high) bin positions, fractional.
    edges: Vec<(f32, f32)>,
    top_hz: u32,
    hann: Vec<f32>,
}

impl Spectrum {
    fn new(total: u64, rate: f32) -> Self {
        // A clip shorter than a few windows has no spectrogram worth drawing.
        let cols = if total >= (WINDOW * 4) as u64 { ((total / HOP as u64) as usize).clamp(1, SPECTRUM_COLS) } else { 0 };
        let top = (SPECTRUM_MAX_HZ as f32).min(rate / 2.0 * 0.98);
        let low = SPECTRUM_MIN_HZ as f32;
        let bin = |hz: f32| hz / rate * WINDOW as f32;
        let edge = |b: usize| low * (top / low).powf(b as f32 / SPECTRUM_BANDS as f32);
        let edges = (0..SPECTRUM_BANDS).map(|b| (bin(edge(b)), bin(edge(b + 1)))).collect();
        let hann = (0..WINDOW).map(|n| 0.5 - 0.5 * (2.0 * PI * n as f32 / (WINDOW - 1) as f32).cos()).collect();
        Spectrum {
            total,
            cols,
            power: vec![0.0; cols * SPECTRUM_BANDS],
            count: vec![0; cols],
            ring: Vec::with_capacity(WINDOW),
            window_start: 0,
            edges,
            top_hz: top as u32,
            hann,
        }
    }

    fn feed(&mut self, position: u64, sample: f32) {
        if self.cols == 0 {
            return;
        }
        if self.ring.is_empty() {
            self.window_start = position;
        }
        self.ring.push(sample);
        if self.ring.len() == WINDOW {
            self.column();
            // Half overlap: the second half becomes the first half of the next window.
            self.ring.drain(..HOP);
        }
    }

    fn column(&mut self) {
        let mut re: Vec<f32> = self.ring.iter().zip(&self.hann).map(|(s, w)| s * w).collect();
        let mut im = vec![0f32; WINDOW];
        fft(&mut re, &mut im);
        // A full-scale sine gives a magnitude of about WINDOW / 4 with this window.
        let scale = WINDOW as f32 / 4.0;
        let mag = |k: usize| {
            let k = k.min(WINDOW / 2 - 1);
            (re[k] * re[k] + im[k] * im[k]).sqrt() / scale
        };
        // The window's middle decides the column it belongs to.
        let middle = self.window_start + (WINDOW / 2) as u64;
        let col = ((middle * self.cols as u64 / self.total.max(1)) as usize).min(self.cols - 1);
        for (band, &(lo, hi)) in self.edges.iter().enumerate() {
            let strength = if hi - lo < 1.0 {
                // Narrower than one bin (the lowest bands): read between the two bins around its centre.
                let at = (lo + hi) / 2.0;
                let k = at.floor() as usize;
                let f = at - k as f32;
                mag(k) * (1.0 - f) + mag(k + 1) * f
            } else {
                (lo.floor() as usize..=hi.ceil() as usize).map(mag).fold(0f32, f32::max)
            };
            self.power[col * SPECTRUM_BANDS + band] += strength * strength;
        }
        self.count[col] += 1;
        self.window_start += HOP as u64;
    }

    fn finish(self) -> Option<Spectrogram> {
        // A song that ended before the length in its header (or has none) leaves empty columns at the end.
        let cols = self.count.iter().rposition(|c| *c > 0).map_or(0, |last| last + 1);
        if cols < 8 {
            return None;
        }
        // Columns the windows skipped (a very short hop) take the previous one.
        let mut db: Vec<f32> = Vec::with_capacity(cols * SPECTRUM_BANDS);
        for col in 0..cols {
            let n = self.count[col].max(1) as f32;
            for band in 0..SPECTRUM_BANDS {
                let p = if self.count[col] == 0 && col > 0 {
                    db_to_power(db[(col - 1) * SPECTRUM_BANDS + band])
                } else {
                    self.power[col * SPECTRUM_BANDS + band] / n
                };
                db.push(10.0 * (p + 1e-12).log10());
            }
        }
        // The loud parts of the song set the top: the 99.5th percentile ignores a stray click.
        let mut sorted = db.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let ceil = sorted[((sorted.len() as f32 * 0.995) as usize).min(sorted.len() - 1)];
        let range = SPECTRUM_RANGE_DB as f32;
        let floor = ceil - range;
        let data = db.iter().map(|v| ((v - floor) / range * 255.0).round().clamp(0.0, 255.0) as u8).collect();
        Some(Spectrogram {
            cols: cols as u16,
            bands: SPECTRUM_BANDS as u16,
            min_hz: SPECTRUM_MIN_HZ,
            max_hz: self.top_hz,
            floor_db: floor.round() as i16,
            ceil_db: ceil.round() as i16,
            data,
        })
    }
}

fn db_to_power(db: f32) -> f32 {
    10f32.powf(db / 10.0)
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
        assert!((60..=SPECTRUM_COLS).contains(&(spectrogram.cols as usize)), "cols {}", spectrogram.cols);
        assert_eq!((spectrogram.min_hz, spectrogram.max_hz), (SPECTRUM_MIN_HZ, 10_804), "the top follows the sample rate");
        // The strongest band of a column sits near 1 kHz: 20 * (540)^(b/128) = 1000 → b ≈ 80.
        let column = &spectrogram.data[..SPECTRUM_BANDS];
        let strongest = column.iter().enumerate().max_by_key(|(_, v)| **v).unwrap().0;
        assert!((77..=83).contains(&strongest), "band {strongest}");
        // The loudest values use the top of the range, and a tone leaves its neighbours well below.
        assert!(*column.iter().max().unwrap() >= 250);
        assert!(column[10] < 60, "a band far from the tone stays dark: {}", column[10]);
        assert_eq!(spectrogram.ceil_db - spectrogram.floor_db, SPECTRUM_RANGE_DB);
        let wave = info.waveform.expect("a decodable song has a real waveform");
        assert!(wave.coarse.len().is_multiple_of(2) && wave.fine.len() >= wave.coarse.len());
        assert!(wave.fine.chunks(2).all(|p| p[0] <= 0 && p[1] >= 0), "low below zero, high above it");
        assert_eq!(wave.fine.iter().map(|v| v.unsigned_abs()).max(), Some(127), "the loudest sample is full height");
    }

    #[test]
    fn the_waveform_keeps_lows_and_highs_apart_and_scales_the_loudest_to_full_height() {
        // A quiet and asymmetric song: the lows reach 0.2, the highs 0.1, so the lows set the full height.
        let lows = [-0.2, -0.1, -0.05, 0.0];
        let highs = [0.1, 0.05, 0.0, 0.1];
        let wave = waveform(&lows, &highs).unwrap();
        assert_eq!(&wave.fine[..2], &[-127, 64], "bucket 0: the low is the loudest, the high is half of it");
        assert_eq!(&wave.fine[2..4], &[-64, 32]);
        assert!(wave.fine.chunks(2).all(|p| p[0] <= 0 && p[1] >= 0));
        // Fewer steps than buckets gives fewer buckets, not invented ones; silence gives nothing.
        assert_eq!(wave.fine.len(), 8);
        assert_eq!(waveform(&[0.0, 0.0], &[0.0, 0.0]), None);
        assert_eq!(waveform(&[], &[]), None);
        // A bucket spanning several steps keeps the lowest low and the highest high.
        let many_lows: Vec<f32> = (0..2400).map(|i| if i == 1 { -1.0 } else { -0.1 }).collect();
        let many_highs: Vec<f32> = (0..2400).map(|i| if i == 0 { 0.5 } else { 0.0 }).collect();
        let coarse = waveform(&many_lows, &many_highs).unwrap().coarse;
        assert_eq!(coarse.len(), WAVE_COARSE * 2);
        assert_eq!(&coarse[..2], &[-127, 64], "two steps per bucket: the spikes are in the first bucket");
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
