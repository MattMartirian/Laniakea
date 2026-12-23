/**
 * "Pick up where I left off" for the video or song open in the viewer. It is off for every file until the user
 * turns it on for that one; then the service keeps where it stopped and the file opens there next time.
 */
import { api } from '../api';

/** Seconds of playback between two saves of the place a followed file is at. */
const SAVE_EVERY = 5;

export class Resume {
  following = $state(false);
  /** Where the file was left, in seconds, when it was opened; 0 when it is not followed. */
  startAt = $state(0);
  /** True once the service has answered for the current file. */
  ready = $state(false);
  private id: string | null = null;
  private lastSaved = -1;

  /** Reads the choice for a video or song, or forgets everything for `null`. */
  async load(id: string | null): Promise<void> {
    this.id = id;
    this.following = false;
    this.startAt = 0;
    this.ready = false;
    this.lastSaved = -1;
    if (!id) return;
    try {
      const r = await api.resume(id);
      if (this.id !== id) return;
      this.following = r.following;
      this.startAt = r.following ? r.atMs / 1000 : 0;
    } catch {
      // A file the service knows nothing about is simply not followed.
    }
    if (this.id === id) this.ready = true;
  }

  async set(on: boolean, seconds: number): Promise<void> {
    const id = this.id;
    if (!id) return;
    await api.setResume(id, on, on ? seconds * 1000 : undefined);
    if (this.id !== id) return;
    this.following = on;
    this.lastSaved = on ? Math.round(seconds) : -1;
  }

  /**
   * Keeps where the file is, when it is followed. While it plays this is called often, so a save is skipped
   * unless the file moved at least `SAVE_EVERY` seconds since the last one; `now` (a pause, leaving) always saves.
   */
  save(seconds: number, now = false): void {
    const id = this.id;
    if (!id || !this.following || !Number.isFinite(seconds)) return;
    const whole = Math.max(0, Math.round(seconds));
    if (whole === this.lastSaved || (!now && Math.abs(whole - this.lastSaved) < SAVE_EVERY)) return;
    this.lastSaved = whole;
    void api.setResume(id, true, whole * 1000).catch(() => undefined);
  }
}
