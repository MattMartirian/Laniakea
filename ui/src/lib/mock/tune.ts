import type { AudioInfo } from '../api/types';
import { hashString } from './random';

/** A short tune made on the spot, as a WAV file, so the audio player can be tried in the mock without any file. */

const RATE = 22_050;
const NOTES = [261.63, 329.63, 392.0, 523.25, 392.0, 329.63];

export function mockTune(seconds = 24): string {
  const count = RATE * seconds;
  const bytes = new Uint8Array(44 + count * 2);
  const view = new DataView(bytes.buffer);
  const text = (at: number, s: string) => [...s].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)));
  text(0, 'RIFF');
  view.setUint32(4, 36 + count * 2, true);
  text(8, 'WAVEfmt ');
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, RATE, true);
  view.setUint32(28, RATE * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  text(36, 'data');
  view.setUint32(40, count * 2, true);
  for (let i = 0; i < count; i++) {
    const t = i / RATE;
    const note = NOTES[Math.floor(t * 2) % NOTES.length] ?? 261.63;
    const beat = (t * 2) % 1;
    const envelope = Math.min(1, beat * 40) * Math.exp(-beat * 3);
    const tone = Math.sin(2 * Math.PI * note * t) + 0.4 * Math.sin(4 * Math.PI * note * t);
    view.setInt16(44 + i * 2, Math.round(tone * envelope * 0.3 * 32767), true);
  }
  return URL.createObjectURL(new Blob([bytes], { type: 'audio/wav' }));
}

/** A made-up description of a song, the same for the same id: tags, a waveform and a spectrogram. */
export function mockAudioInfo(id: string): AudioInfo {
  let seed = hashString(id) || 1;
  const next = () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 0x1_0000_0000;
  };
  let level = 0.5;
  const peaks = Array.from({ length: 1024 }, (_, i) => {
    level = Math.min(1, Math.max(0.08, level + (next() - 0.5) * 0.25));
    const swell = 0.6 + 0.4 * Math.sin(i / 60);
    return Math.round(Math.sqrt(level * swell) * 255);
  });
  // A real-looking waveform: a kick every beat that swings further down than up, and a wandering tone with an offset.
  const wave = (count: number): number[] => {
    const out: number[] = [];
    for (let i = 0; i < count; i++) {
      const t = (i / count) * 24;
      const kick = Math.max(0, 1 - ((t * 2) % 1) * 4);
      const body = 0.3 + 0.2 * Math.sin(t * 1.3) + 0.1 * next();
      const high = Math.min(1, body * 0.7 + kick * 0.45);
      const low = Math.min(1, body * 0.9 + kick * 0.95);
      out.push(Math.round(-low * 127), Math.round(high * 127));
    }
    return out;
  };
  const cols = 768;
  const bands = 128;
  const data: number[] = [];
  for (let c = 0; c < cols; c++) {
    // A beat every 24 columns that hits the bass, a melody that wanders over a few bands, and a gentle tilt.
    const beat = Math.max(0, 1 - ((c % 24) / 24) * 3);
    const note = 38 + Math.round(26 * (0.5 + 0.5 * Math.sin(c / 29)));
    for (let b = 0; b < bands; b++) {
      const tilt = Math.max(0, 1 - b / (bands * 0.95));
      const bass = beat * Math.max(0, 1 - b / 26);
      const tone = [1, 2, 3].reduce((sum, h) => sum + Math.max(0, 1 - Math.abs(b - (note + h * 17)) / 2.2) / h, 0) * 0.55;
      const level = 0.12 + 0.34 * tilt + 0.5 * bass + tone * 0.6;
      data.push(Math.round(Math.min(1, level * (0.8 + 0.3 * next())) * 255));
    }
  }
  return {
    durationMs: 24_000,
    sampleRate: 22_050,
    channels: 1,
    bitrateKbps: 353,
    bitDepth: 16,
    format: 'wav',
    hasCover: false,
    tags: [
      { key: 'title', value: 'Sunrise over the harbor', common: true },
      { key: 'artist', value: 'The Test Orchestra', common: true },
      { key: 'album', value: 'Imaginary Songs', common: true },
      { key: 'year', value: '2026', common: true },
      { key: 'Encoder', value: 'Mock 1.0', common: false },
    ],
    peaks,
    waveform: { coarse: wave(1200), fine: wave(960) },
    spectrogram: { cols, bands, minHz: 20, maxHz: 20000, floorDb: -88, ceilDb: -13, data },
  };
}
