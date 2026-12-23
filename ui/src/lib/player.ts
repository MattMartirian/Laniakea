/** Taking a picture of the frame a video shows. The controls themselves live in `video-controls.svelte.ts`. */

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
