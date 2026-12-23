/**
 * What the controls of the viewer need from whatever plays: a video element, or the player of an animated GIF.
 * An HTMLVideoElement fits this as it is.
 */
export interface Playable extends EventTarget {
  currentTime: number;
  readonly duration: number;
  readonly paused: boolean;
  readonly ended: boolean;
  /** A seek is still on its way: reverse playback waits for it before asking for the next one. */
  readonly seeking?: boolean;
  muted: boolean;
  volume: number;
  playbackRate: number;
  preservesPitch: boolean;
  loop: boolean;
  play(): Promise<void>;
  pause(): void;
  /** The time of the frame after or before the one on screen, when frames are not all the same length (a GIF). */
  stepTarget?(dir: 1 | -1): number;
  /** Something to draw the frame on screen from (histogram, thumbnail), when the player is not a video element. */
  readonly frameSource?: CanvasImageSource;
}

/** The image of the frame on screen, to draw on a canvas. */
export function frameSourceOf(player: Playable): CanvasImageSource | undefined {
  return player instanceof HTMLVideoElement ? player : player.frameSource;
}
