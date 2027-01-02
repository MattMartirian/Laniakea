/**
 * The thumbnails of Public seen lately, kept in memory so going back to them does not ask for them again. The list only
 * has the cards near the screen, and nothing the service answers is kept by the browser on its own: a file that is public
 * now may be in a protected zone later, and a kept picture would outlive the move. So this holds only what is public, and
 * lets go of everything whenever the library changes.
 */

/** How many are kept. Each is a file of about 100 to 200 KB; the browser drops and redoes the decoded pictures by itself. */
export const MAX_KEPT = 800;

export class Recent<T> {
  private kept = new Map<string, T>();
  private room: number;

  constructor(room = MAX_KEPT) {
    this.room = room;
  }

  /** Whether it is here; asking for it makes it the last to go. */
  has(key: string): boolean {
    const found = this.kept.get(key);
    if (found === undefined) return false;
    this.kept.delete(key);
    this.kept.set(key, found);
    return true;
  }

  /** Keeps what `make` gives, unless it is already here, and drops the oldest one when there is no room. */
  keep(key: string, make: () => T): void {
    if (this.has(key)) return;
    this.kept.set(key, make());
    if (this.kept.size > this.room) this.kept.delete(this.kept.keys().next().value!);
  }

  clear(): void {
    this.kept.clear();
  }
}

/**
 * By address. A picture that some element of the page holds is drawn by any other with the same address at once and
 * without a request, so holding an element that is not on the page is enough.
 */
export const recentThumbs = new Recent<HTMLImageElement>();

export function holder(src: string): HTMLImageElement {
  const img = new Image();
  img.src = src;
  return img;
}
