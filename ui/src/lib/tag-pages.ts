/**
 * Pages of tag pills for a bar of a few fixed rows. A pill goes into the first row where it still
 * fits, and a page ends when the last row is full. Each row has its own width, because the search
 * box takes part of the first row and the page buttons part of the last.
 */

export const PILL_GAP = 6;

/** Widths measured with a canvas, so the page break matches what the browser lays out. */
export class TextMeter {
  private ctx = document.createElement('canvas').getContext('2d');
  private cache = new Map<string, number>();
  private font = '';

  /** Sets the font to measure with, e.g. `13px Inter`. A different font clears what was measured. */
  use(font: string): void {
    if (font === this.font) return;
    this.font = font;
    this.cache.clear();
    if (this.ctx) this.ctx.font = font;
  }

  width(text: string): number {
    let w = this.cache.get(text);
    if (w === undefined) {
      w = this.ctx ? this.ctx.measureText(text).width : text.length * 7;
      this.cache.set(text, w);
    }
    return w;
  }
}

/** Splits `items` into pages of rows. A row narrower than `MIN_ROW` is skipped. */
export function packPages<T>(items: T[], widthOf: (item: T) => number, caps: number[]): T[][][] {
  const MIN_ROW = 60;
  const pages: T[][][] = [];
  let rows: T[][] = caps.map(() => []);
  let row = 0;
  let used = 0;
  const usable = (r: number) => caps[r] >= MIN_ROW;
  while (row < caps.length && !usable(row)) row++;
  for (const item of items) {
    const w = Math.min(widthOf(item), Math.max(caps[row] ?? 0, MIN_ROW));
    for (;;) {
      if (row >= caps.length) {
        pages.push(rows);
        rows = caps.map(() => []);
        row = 0;
        while (row < caps.length && !usable(row)) row++;
        used = 0;
        if (row >= caps.length) return pages;
        continue;
      }
      const need = used === 0 ? w : used + PILL_GAP + w;
      if (need <= caps[row] || rows[row].length === 0) {
        rows[row].push(item);
        used = need;
        break;
      }
      row++;
      while (row < caps.length && !usable(row)) row++;
      used = 0;
    }
  }
  if (rows.some((r) => r.length > 0) || pages.length === 0) pages.push(rows);
  return pages;
}
