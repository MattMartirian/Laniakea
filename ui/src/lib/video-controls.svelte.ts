/**
 * The state and the actions of one video player: what the bar shows and what the keys and the menus do.
 * It follows a video element, so the bar, the viewer's keys and the menus all read and change the same thing.
 * The arithmetic lives in `player-math.ts`.
 */
import type { Playable } from './playable';
import {
  type Section,
  clampTime,
  confineJump,
  confineStep,
  cycleSpeed,
  frameLength,
  frameStepTarget,
  reverseStep,
  levelToGain,
  loopTarget,
  markEnd,
  markStart,
  moveEdge,
  stepSpeed,
  touchSection,
} from './player-math';

const KEY = 'laniakea.player';

export const SKIPS = [2, 5, 10] as const;
export type Skip = (typeof SKIPS)[number];

interface Saved {
  level: number;
  muted: boolean;
  keepPitch: boolean;
  skip: Skip;
  repeatAll: boolean;
  remaining: boolean;
  immersive: boolean;
}

const DEFAULTS: Saved = { level: 1, muted: false, keepPitch: true, skip: 5, repeatAll: false, remaining: false, immersive: false };

function load(): Saved {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) ?? 'null') as Partial<Saved> | null;
    if (!raw || typeof raw !== 'object') return { ...DEFAULTS };
    const num = (v: unknown, lo: number, hi: number, d: number) => (typeof v === 'number' && v >= lo && v <= hi ? v : d);
    return {
      level: num(raw.level, 0, 1, DEFAULTS.level),
      muted: raw.muted === true,
      keepPitch: raw.keepPitch !== false,
      skip: SKIPS.includes(raw.skip as Skip) ? (raw.skip as Skip) : DEFAULTS.skip,
      repeatAll: raw.repeatAll === true,
      remaining: raw.remaining === true,
      immersive: raw.immersive === true,
    };
  } catch {
    // A damaged value is just ignored.
    return { ...DEFAULTS };
  }
}

/** Whether videos and GIFs start over by themselves, as the viewer will open them. */
export function savedRepeatAll(): boolean {
  return load().repeatAll;
}

/** Remembers the choice for the next video or GIF opened; the viewer's own menu changes the same value. */
export function saveRepeatAll(on: boolean): void {
  try {
    localStorage.setItem(KEY, JSON.stringify({ ...load(), repeatAll: on }));
  } catch {
    // Storage may be unavailable: the choice then lasts only until the viewer closes.
  }
}

export class VideoControls {
  /** Seconds played, and the length of the video (0 until known). */
  time = $state(0);
  length = $state(0);
  paused = $state(true);
  /** The volume slider position, 0 to 1. The player gets its square (see `levelToGain`). */
  level = $state(1);
  muted = $state(false);
  rate = $state(1);
  /** True keeps the voice's pitch when the speed changes; false lets it change like a tape. */
  keepPitch = $state(true);
  /** How far the skip buttons jump. */
  skip = $state<Skip>(5);
  section = $state<Section>({ a: null, b: null });
  repeatAll = $state(false);
  /** The playhead refuses to leave the section: a click before or after it leaves the video where it was. */
  confined = $state(false);
  /** Plays backwards: the browser cannot, so the playhead is moved back frame by frame while the player is paused. */
  reverse = $state(false);
  /** Backwards playback is running (the player itself is paused then). */
  backing = $state(false);
  /** The time field of the bar is open, to type a moment to jump to. */
  jumping = $state(false);

  /** Full screen the immersive way: the video takes the whole screen and the controls hide when nothing moves. */
  immersive = $state(false);
  /** The right-hand time shows what is left instead of the total. */
  remaining = $state(false);
  /** How long one frame lasts, measured while the video plays. */
  frame = $state(1 / 30);

  private video: Playable | undefined;
  private scrubbing = false;
  private backRaf = 0;

  /** Follows `video` until the returned function is called. */
  attach(video: Playable): () => void {
    this.video = video;
    const saved = load();
    this.level = saved.level;
    this.muted = saved.muted;
    // A video always opens at normal speed; only the pitch choice is remembered.
    this.rate = 1;
    this.keepPitch = saved.keepPitch;
    this.skip = saved.skip;
    this.repeatAll = saved.repeatAll;
    this.remaining = saved.remaining;
    this.immersive = saved.immersive;
    this.section = { a: null, b: null };
    this.confined = false;
    this.reverse = false;
    this.stopBack();
    this.apply();

    const sync = () => {
      if (!this.scrubbing) this.time = video.currentTime;
      this.length = Number.isFinite(video.duration) ? video.duration : 0;
      this.paused = video.paused && !this.backing;
      this.muted = video.muted;
      this.rate = video.playbackRate;
    };
    // The section repeats when playback runs into its end. A video put past the end by a click stays there.
    let before = video.currentTime;
    const wrap = () => {
      const now = video.currentTime;
      const end = this.section.b;
      const target = end !== null && before < end ? loopTarget(now, this.section) : null;
      if (target !== null) video.currentTime = target;
      before = target ?? now;
    };
    // A seek (a click, a skip) is not playback running into the end: wherever it lands, that is the new "before".
    const moved = () => {
      before = video.currentTime;
    };
    video.addEventListener('seeking', moved);
    const events = ['timeupdate', 'durationchange', 'loadedmetadata', 'play', 'pause', 'ended', 'volumechange', 'ratechange', 'seeked'];
    for (const e of events) video.addEventListener(e, sync);

    // `timeupdate` comes a few times a second; while playing, the timeline and the section follow every frame.
    let raf = 0;
    const follow = () => {
      wrap();
      sync();
      raf = requestAnimationFrame(follow);
    };
    const start = () => {
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(follow);
    };
    const stop = () => cancelAnimationFrame(raf);
    video.addEventListener('play', start);
    video.addEventListener('pause', stop);
    video.addEventListener('ended', stop);
    if (!video.paused) start();

    // The gaps between the frames shown say how long a frame is, for stepping one at a time.
    const gaps: number[] = [];
    let last = -1;
    let frameCallback = 0;
    const element = video instanceof HTMLVideoElement && typeof video.requestVideoFrameCallback === 'function' ? video : null;
    const measure = (_now: number, meta: VideoFrameCallbackMetadata) => {
      if (last >= 0 && meta.mediaTime > last) gaps.push(meta.mediaTime - last);
      last = meta.mediaTime;
      if (gaps.length > 40) gaps.shift();
      if (gaps.length >= 8) this.frame = frameLength(gaps);
      frameCallback = element?.requestVideoFrameCallback(measure) ?? 0;
    };
    if (element) frameCallback = element.requestVideoFrameCallback(measure);

    sync();
    return () => {
      for (const e of events) video.removeEventListener(e, sync);
      video.removeEventListener('seeking', moved);
      video.removeEventListener('play', start);
      video.removeEventListener('pause', stop);
      video.removeEventListener('ended', stop);
      cancelAnimationFrame(raf);
      this.stopBack();
      if (element) element.cancelVideoFrameCallback(frameCallback);
      if (this.video === video) this.video = undefined;
    };
  }

  private apply(): void {
    const v = this.video;
    if (!v) return;
    v.volume = levelToGain(this.level);
    v.muted = this.muted;
    v.playbackRate = this.rate;
    v.preservesPitch = this.keepPitch;
    v.loop = this.repeatAll;
  }

  private save(): void {
    const saved: Saved = {
      level: this.level,
      muted: this.muted,
      keepPitch: this.keepPitch,
      skip: this.skip,
      repeatAll: this.repeatAll,
      remaining: this.remaining,
      immersive: this.immersive,
    };
    try {
      localStorage.setItem(KEY, JSON.stringify(saved));
    } catch {
      // Without storage the choices just last until the viewer closes.
    }
  }

  // Playing and moving.

  togglePlay(): void {
    const v = this.video;
    if (!v) return;
    if (this.backing) {
      this.stopBack();
      return;
    }
    if (this.reverse) {
      this.startBack();
      return;
    }
    // A rejected play() (the file cannot be decoded) is shown by the viewer through the error event.
    if (v.paused || v.ended) void v.play().catch(() => undefined);
    else v.pause();
  }

  /** False when a jump to `time` would be refused because the player is confined to a section. */
  canSeek(time: number): boolean {
    return !this.confined || confineJump(this.section, time) !== null;
  }

  /** Jumps to `time`, unless the player is confined to a section and `time` is outside it. */
  seek(time: number): void {
    const target = this.confined ? confineJump(this.section, time) : time;
    if (target !== null) this.go(target);
  }

  private go(time: number): void {
    const v = this.video;
    if (!v) return;
    this.time = time;
    v.currentTime = clampTime(time, v.duration);
  }

  /** A relative move (skip, frame): inside a confined section it stops at the end instead of being refused. */
  private move(time: number): void {
    this.go(this.confined ? confineStep(this.section, time) : time);
  }

  /** The timeline is being dragged: its handle is not moved by the player's own clock meanwhile. */
  scrub(on: boolean): void {
    this.scrubbing = on;
  }

  skipBy(seconds: number): void {
    if (this.video) this.move(this.video.currentTime + seconds);
  }

  setSkip(seconds: Skip): void {
    this.skip = seconds;
    this.save();
  }

  /** Shows the frame after or before the one on screen. Playback stops, as it would to look at a frame. */
  step(dir: 1 | -1): void {
    const v = this.video;
    if (!v) return;
    this.stopBack();
    v.pause();
    this.move(v.stepTarget ? v.stepTarget(dir) : frameStepTarget(v.currentTime, this.frame, dir, v.duration));
  }

  // Playing backwards. A browser plays forward only, so while this runs the player is paused and the playhead
  // is moved back by the time that went by (at the chosen speed), one seek after another. It is as smooth as the
  // player can seek: a GIF, or a video with frequent keyframes, moves well; a video with long groups of pictures
  // shows fewer, uneven frames. There is no sound.

  /** Chooses the direction. A playing video turns around where it is. */
  setReverse(on: boolean): void {
    if (this.reverse === on) return;
    const wasPlaying = this.backing || (this.video ? !this.video.paused : false);
    this.reverse = on;
    this.stopBack();
    this.video?.pause();
    if (wasPlaying) this.togglePlay();
  }

  private startBack(): void {
    const v = this.video;
    if (!v) return;
    v.pause();
    // At the very beginning there is nowhere to go back to: start over from the end (of the section, if marked).
    if (v.currentTime <= 0.001) this.go(this.section.b !== null && this.section.a !== null && this.section.b > this.section.a ? this.section.b : v.duration);
    this.backing = true;
    this.paused = false;
    let last = performance.now();
    const tick = (now: number) => {
      if (!this.backing || !this.video) return;
      // One seek at a time; the time that passes meanwhile is not lost, it is taken at the next one.
      if (!v.seeking) {
        const step = reverseStep(v.currentTime, ((now - last) / 1000) * v.playbackRate, this.section, Number.isFinite(v.duration) ? v.duration : 0, this.repeatAll);
        last = now;
        this.go(step.time);
        if (step.stop) {
          this.stopBack();
          return;
        }
      }
      this.backRaf = requestAnimationFrame(tick);
    };
    this.backRaf = requestAnimationFrame(tick);
  }

  private stopBack(): void {
    cancelAnimationFrame(this.backRaf);
    if (this.backing) {
      this.backing = false;
      this.paused = true;
    }
  }

  // Sound.

  setLevel(level: number): void {
    this.level = Math.min(1, Math.max(0, level));
    this.muted = this.level === 0;
    this.apply();
    this.save();
  }

  nudgeLevel(delta: number): void {
    this.setLevel(this.level + delta);
  }

  toggleMute(): void {
    // Turning the sound on from silence goes back to an audible level, not to nothing.
    if (this.muted && this.level === 0) this.level = 0.5;
    this.muted = !this.muted;
    this.apply();
    this.save();
  }

  /** The level the player is at right now, as a share of the slider, for display. */
  get shownLevel(): number {
    return this.muted ? 0 : this.level;
  }

  // Speed.

  setRate(rate: number): void {
    this.rate = rate;
    this.apply();
  }

  /** A click on the speed button: 0.5x, 0.75x, 1x, 1.25x, 1.5x, 2x, and back to 0.5x. */
  cycleRate(): void {
    this.setRate(cycleSpeed(this.rate));
  }

  nudgeRate(dir: 1 | -1): void {
    this.setRate(stepSpeed(this.rate, dir));
  }

  setKeepPitch(keep: boolean): void {
    this.keepPitch = keep;
    this.apply();
    this.save();
  }

  // Repeating.

  /** The section button: the start here, then the end here, then the nearest of the two moves here. */
  touchSection(): void {
    this.section = touchSection(this.section, this.time);
  }

  markStartHere(): void {
    this.section = markStart(this.section, this.time);
  }

  markEndHere(): void {
    this.section = markEnd(this.section, this.time);
  }

  /** Drags one mark of the section to `time`; the video does not move. */
  setEdge(edge: 'a' | 'b', time: number): void {
    if (this.length > 0) this.section = moveEdge(this.section, edge, time, this.length);
  }

  clearSection(): void {
    this.section = { a: null, b: null };
  }

  setConfined(on: boolean): void {
    this.confined = on;
  }

  setRepeatAll(on: boolean): void {
    this.repeatAll = on;
    this.apply();
    this.save();
  }

  setImmersive(on: boolean): void {
    this.immersive = on;
    this.save();
  }

  toggleRemaining(): void {
    this.remaining = !this.remaining;
    this.save();
  }
}
