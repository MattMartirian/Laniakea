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
