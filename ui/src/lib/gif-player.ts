/**
 * Plays an animated GIF on a canvas, with the surface of a video (time, speed, pause, seeking), so the same bar
 * and keys drive both. The browser's own decoder (`ImageDecoder`) does the decoding, inside the window: nothing is
 * sent anywhere. Drawing on a canvas keeps transparency, and lets the player stop on any frame, which an
 * `<img>` cannot do.
 */
import { type Timeline, buildTimeline, frameAt, stepTime } from './gif-timeline';
import type { Playable } from './playable';

/** A GIF with more frames than this is shown as a still image: indexing it would take too long. */
const MAX_FRAMES = 5000;

export function canPlayGifs(): boolean {
  return typeof ImageDecoder === 'function';
}

export class GifPlayer extends EventTarget implements Playable {
  readonly canvas = document.createElement('canvas');
  readonly width: number;
  readonly height: number;
  muted = true;
  volume = 0;
  preservesPitch = true;
  loop = false;

  private time = 0;
  private rate = 1;
  private playing = false;
  private finished = false;
  /** While playing: when (performance.now) the clock was last set, and what time it showed then. */
  private clockFrom = 0;
  private clockAt = 0;
  private raf = 0;
  private shown = -1;
  private drawing = false;
  private wanted = -1;
  private closed = false;

  private constructor(
    private readonly decoder: ImageDecoder,
    private readonly line: Timeline,
    width: number,
    height: number,
  ) {
    super();
    this.width = width;
    this.height = height;
    this.canvas.width = width;
    this.canvas.height = height;
  }

  /**
   * Opens the GIF at `url`. Null when it has a single frame (it is a picture, not an animation), when it is too
   * long to index, or when the browser cannot decode it: the caller keeps showing it as an image.
   */
  static async open(url: string, signal?: AbortSignal): Promise<GifPlayer | null> {
    if (!canPlayGifs()) return null;
    const response = await fetch(url, { signal });
    if (!response.ok) return null;
    const data = await response.arrayBuffer();
    if (signal?.aborted) return null;
    const decoder = new ImageDecoder({ data, type: 'image/gif' });
    try {
      await decoder.tracks.ready;
      const count = decoder.tracks.selectedTrack?.frameCount ?? 0;
      if (count < 2 || count > MAX_FRAMES) {
        decoder.close();
        return null;
      }
      // One pass over the frames for how long each lasts: the file does not list them apart from decoding.
      const holds: number[] = [];
      let width = 0;
      let height = 0;
      for (let i = 0; i < count; i++) {
        if (signal?.aborted) {
          decoder.close();
          return null;
        }
        const { image } = await decoder.decode({ frameIndex: i });
        holds.push((image.duration ?? 0) / 1000);
        width = image.displayWidth;
        height = image.displayHeight;
        image.close();
      }
      const player = new GifPlayer(decoder, buildTimeline(holds), width, height);
      await player.draw(0);
      return player;
    } catch {
      decoder.close();
      return null;
    }
  }

  /** Frees the decoder. The player does nothing after this. */
  dispose(): void {
    this.closed = true;
    cancelAnimationFrame(this.raf);
    this.decoder.close();
  }

  // The surface of a media element.

  get duration(): number {
    return this.line.total;
  }

  get paused(): boolean {
    return !this.playing;
  }

  get ended(): boolean {
    return this.finished;
  }

  get frameSource(): CanvasImageSource {
    return this.canvas;
  }

  get currentTime(): number {
    return this.playing ? this.clock() : this.time;
  }

  set currentTime(value: number) {
    const time = Math.min(this.line.total, Math.max(0, Number.isFinite(value) ? value : 0));
    this.emit('seeking');
    this.time = time;
    this.finished = false;
    if (this.playing) this.restartClock();
    void this.show(time).then(() => {
      this.emit('seeked');
      this.emit('timeupdate');
    });
  }

  get playbackRate(): number {
    return this.rate;
  }

  set playbackRate(value: number) {
    if (!(value > 0) || value === this.rate) return;
    // The clock keeps the moment it is at when the speed changes.
    this.time = this.currentTime;
    this.rate = value;
    if (this.playing) this.restartClock();
    this.emit('ratechange');
  }

  stepTarget(dir: 1 | -1): number {
    return stepTime(this.line, this.currentTime, dir);
  }

  async play(): Promise<void> {
    if (this.playing || this.closed) return;
    if (this.finished || this.time >= this.line.total) {
      this.time = 0;
      this.finished = false;
    }
    this.playing = true;
    this.restartClock();
    this.emit('play');
    this.raf = requestAnimationFrame(this.tick);
  }

  pause(): void {
    if (!this.playing) return;
    this.time = this.clock();
    this.playing = false;
    cancelAnimationFrame(this.raf);
    this.emit('pause');
  }

  // The clock.

  private clock(): number {
    const now = this.clockAt + ((performance.now() - this.clockFrom) / 1000) * this.rate;
    return Math.min(this.line.total, now);
  }

  private restartClock(): void {
    this.clockFrom = performance.now();
    this.clockAt = this.time;
  }

  private tick = (): void => {
    if (!this.playing || this.closed) return;
    let time = this.clock();
    if (time >= this.line.total) {
      if (this.loop) {
        time = 0;
        this.time = 0;
        this.restartClock();
      } else {
        this.time = this.line.total;
        this.playing = false;
        this.finished = true;
        void this.show(this.line.total);
        this.emit('timeupdate');
        this.emit('pause');
        this.emit('ended');
        return;
      }
    }
    void this.show(time);
    this.raf = requestAnimationFrame(this.tick);
  };

  // The picture.

  /** Draws the frame that belongs to `time`, if it is not already there. */
  private async show(time: number): Promise<void> {
    const index = frameAt(this.line, time);
    if (index === this.shown) return;
    this.wanted = index;
    // One decode at a time: when it is slow, frames are skipped, and the clock keeps running.
    if (this.drawing) return;
    this.drawing = true;
    try {
      while (!this.closed && this.wanted !== this.shown) {
        const next = this.wanted;
        await this.draw(next);
      }
    } finally {
      this.drawing = false;
    }
    this.emit('timeupdate');
  }

  private async draw(index: number): Promise<void> {
    try {
      const { image } = await this.decoder.decode({ frameIndex: index });
      if (this.closed) {
        image.close();
        return;
      }
      const context = this.canvas.getContext('2d');
      // Frames are whole pictures: clearing first keeps a transparent one from showing the one before.
      context?.clearRect(0, 0, this.width, this.height);
      context?.drawImage(image, 0, 0);
      image.close();
      this.shown = index;
    } catch {
      // A frame that cannot be decoded is skipped; the one on screen stays.
      this.shown = index;
    }
  }

  private emit(type: string): void {
    this.dispatchEvent(new Event(type));
  }
}
