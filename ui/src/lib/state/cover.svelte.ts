/**
 * Hides what is on screen while the window is not the one in use, so nothing protected is read over a shoulder, in the
 * window switcher or in a shared screen. Only while something protected is open, and only if the user wants it.
 */
import { holdsProtected } from '../zones';
import { library } from './library.svelte';
import { settings } from './settings.svelte';

/** Enough for the screen to be drawn again, and too little to be noticed. */
const PAINT_MS = 50;

class Cover {
  private away = $state(false);
  /** Files are being dragged onto the window from another one: the user has to see where they go. */
  receiving = $state(false);

  on = $derived(this.away && !this.receiving && settings.coverInBackground && holdsProtected(library.tree));

  leave(): void {
    this.away = true;
  }

  back(): void {
    this.away = false;
  }

  /**
   * Covers before the window is minimized, because the system keeps the last picture of it to show in the taskbar.
   * Resolves once it has had time to be drawn.
   */
  async beforeMinimize(): Promise<void> {
    this.leave();
    if (!this.on) return;
    await new Promise((done) => setTimeout(done, PAINT_MS));
  }
}

export const cover = new Cover();
