/**
 * How big the cards are, as a factor on a layout's own card width. Ctrl and
 * the mouse wheel change it; it is remembered between sessions.
 */
const KEY = 'laniakea.itemZoom';
const MIN = 0.4;
const MAX = 6;

function read(): number {
  const value = Number(localStorage.getItem(KEY));
  return Number.isFinite(value) && value >= MIN && value <= MAX ? value : 1;
}

class Zoom {
  factor = $state(read());

  set(value: number): void {
    this.factor = Math.min(MAX, Math.max(MIN, value));
    localStorage.setItem(KEY, String(this.factor));
  }
}

export const zoom = new Zoom();
