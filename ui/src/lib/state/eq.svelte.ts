/**
 * The equalizer of the video or song open in the viewer. The settings belong to the file: they are read when it
 * opens, changed by the panel, and saved a moment after the last change. A file left flat keeps nothing.
 */
import { api } from '../api';
import { defaultEq, isDefaultEq, sanitizeEq, type EqSettings } from '../eq';

/** How long after the last change the settings are saved, so dragging a slider is one save, not hundreds. */
const SAVE_AFTER_MS = 500;

export class Equalizer {
  eq = $state<EqSettings>(defaultEq());
  /** True once the service has answered for the current file. */
  ready = $state(false);
  /** The panel is open. Not kept between files: it opens on request. */
  open = $state(false);
  private id: string | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private dirty = false;

  /** Reads the settings of a video or song, or forgets everything for `null`. */
  async load(id: string | null): Promise<void> {
    this.flush();
    this.id = id;
    this.eq = defaultEq();
    this.ready = false;
    if (!id) return;
    try {
      const raw = await api.eq(id);
      if (this.id !== id) return;
      this.eq = sanitizeEq(raw as Partial<EqSettings> | null);
    } catch {
      // A file the service knows nothing about plays flat.
    }
    if (this.id === id) this.ready = true;
  }

  /** Changes the settings and schedules the save. */
  update(change: (draft: EqSettings) => void): void {
    if (!this.id) return;
    const draft = structuredClone($state.snapshot(this.eq)) as EqSettings;
    change(draft);
    this.eq = sanitizeEq(draft);
    this.dirty = true;
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.flush(), SAVE_AFTER_MS);
  }

  /** Saves now what is waiting to be saved (leaving the file, closing the viewer). */
  flush(): void {
    clearTimeout(this.timer);
    const id = this.id;
    if (!id || !this.dirty) return;
    this.dirty = false;
    const settings = isDefaultEq(this.eq) ? null : $state.snapshot(this.eq);
    void api.setEq(id, settings).catch(() => undefined);
  }
}
