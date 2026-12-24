/**
 * Makes the first thumbnail of videos that have none. The browser's own video engine decodes a frame (nothing in
 * the service reads video), the frame goes to the service, which draws it again before keeping it, and the video's
 * real size and length are reported along with it. One video at a time, so a folder of videos does not make the
 * window crawl.
 */
import { api } from './api';
import type { Item } from './api/types';
import { captureFrame } from './player';
import { bumpThumb } from './state/thumbversion.svelte';

const queue: Item[] = [];
const seen = new Set<string>();
/** How many times a video's frame has failed to come: a busy window or a slow disk should not leave it blank for the session. */
const failures = new Map<string, number>();
const MAX_TRIES = 3;
let running = false;
let onChanged: (() => void) | undefined;

/** Called after a video's size or length changed, so lists can lay out again. */
export function whenVideoMetaChanges(callback: () => void): void {
  onChanged = callback;
}

export function requestFrame(item: Item): void {
  if (item.kind !== 'video' || item.missing || seen.has(item.id)) return;
  seen.add(item.id);
  queue.push(item);
  void run();
}

/** Where to take the frame: a moment in, since the very first frame is often black. */
function pickTime(duration: number): number {
  return Number.isFinite(duration) && duration > 0 ? Math.min(1, duration * 0.1) : 0;
}

function frameOf(item: Item): Promise<{ blob: Blob; width: number; height: number; duration: number }> {
  return new Promise((resolve, reject) => {
    const src = api.fileUrl(item);
    if (!src) return reject(new Error('no_source'));
    const video = document.createElement('video');
    video.muted = true;
    video.preload = 'auto';
    const done = (fn: () => void) => {
      clearTimeout(timer);
      video.removeAttribute('src');
      video.load();
      fn();
    };
    const timer = setTimeout(() => done(() => reject(new Error('timeout'))), 20_000);
    video.onerror = () => done(() => reject(new Error('unsupported')));
    video.onloadedmetadata = () => {
      video.currentTime = pickTime(video.duration);
    };
    video.onseeked = () => {
      const { videoWidth: width, videoHeight: height, duration } = video;
      captureFrame(video).then(
        (blob) => done(() => resolve({ blob, width, height, duration: Math.round(duration * 1000) })),
        (err) => done(() => reject(err)),
      );
    };
    video.src = src;
  });
}

async function run(): Promise<void> {
  if (running) return;
  running = true;
  let changed = false;
  try {
    for (let item = queue.shift(); item; item = queue.shift()) {
      try {
        const frame = await frameOf(item);
        await api.setThumbnail(item.id, frame.blob);
        bumpThumb(item.id);
        if (frame.width > 0 && frame.height > 0 && Number.isFinite(frame.duration)) {
          await api.setVideoMeta(item.id, { width: frame.width, height: frame.height, duration: frame.duration });
          changed = true;
        }
      } catch {
        // A format the window cannot play keeps the placeholder card, but only after a few tries: the first can fail
        // just because the window was busy.
        const tries = (failures.get(item.id) ?? 0) + 1;
        failures.set(item.id, tries);
        if (tries < MAX_TRIES) {
          const again = item;
          setTimeout(() => {
            seen.delete(again.id);
            requestFrame(again);
          }, 3000 * tries);
        }
      }
    }
  } finally {
    running = false;
    if (changed) onChanged?.();
  }
}
