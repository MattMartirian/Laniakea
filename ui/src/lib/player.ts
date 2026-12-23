/** Small helpers over a video element, shared by the player's bar and the viewer's keys. */

export const SPEEDS = [0.5, 0.75, 1, 1.25, 1.5, 2];

export function togglePlay(video: HTMLVideoElement | undefined): void {
  if (!video) return;
  // A rejected play() (the file cannot be decoded) is shown by the viewer through the error event.
  if (video.paused || video.ended) void video.play().catch(() => undefined);
  else video.pause();
}

export function seekBy(video: HTMLVideoElement | undefined, seconds: number): void {
  if (!video || !Number.isFinite(video.duration)) return;
  video.currentTime = Math.min(video.duration, Math.max(0, video.currentTime + seconds));
}

export function toggleMute(video: HTMLVideoElement | undefined): void {
  if (video) video.muted = !video.muted;
}

/** The next speed of the list, wrapping around. */
export function nextSpeed(rate: number): number {
  const next = SPEEDS.find((s) => s > rate + 1e-6);
  return next ?? SPEEDS[0];
}

const VOLUME_KEY = 'laniakea.volume';

/** Gives the video the volume the user left last time and remembers every change. Returns the cleanup. */
export function rememberVolume(video: HTMLVideoElement): () => void {
  try {
    const saved = JSON.parse(localStorage.getItem(VOLUME_KEY) ?? 'null') as { volume?: number; muted?: boolean } | null;
    if (saved && typeof saved.volume === 'number') video.volume = Math.min(1, Math.max(0, saved.volume));
    if (saved && typeof saved.muted === 'boolean') video.muted = saved.muted;
  } catch {
    // A damaged value is just ignored.
  }
  const save = () => localStorage.setItem(VOLUME_KEY, JSON.stringify({ volume: video.volume, muted: video.muted }));
  video.addEventListener('volumechange', save);
  return () => video.removeEventListener('volumechange', save);
}

/** The frame on screen as a JPEG no larger than `edge` pixels on its longest side. */
export function captureFrame(video: HTMLVideoElement, edge = 640): Promise<Blob> {
  const { videoWidth: w, videoHeight: h } = video;
  if (!w || !h) return Promise.reject(new Error('no_frame'));
  const scale = Math.min(1, edge / Math.max(w, h));
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(w * scale));
  canvas.height = Math.max(1, Math.round(h * scale));
  const context = canvas.getContext('2d');
  if (!context) return Promise.reject(new Error('no_canvas'));
  context.drawImage(video, 0, 0, canvas.width, canvas.height);
  return new Promise((resolve, reject) => canvas.toBlob((b) => (b ? resolve(b) : reject(new Error('no_frame'))), 'image/jpeg', 0.85));
}
