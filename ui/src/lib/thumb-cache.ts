/**
 * The thumbnails seen lately, kept in memory so going back to them does not ask for them again. The list only has the cards
 * near the screen, and nothing the service answers is kept by the browser on its own: a kept picture could outlive a move to
 * a more protected zone, or a lock. So this lets go of everything whenever the library changes or anything locks, and never
 * holds what is in Hidden.
 */

/**
 * How many are kept, by the memory of the computer in GB (a rough figure, and some browsers give none). Each is a
 * file of about 100 to 200 KB, and 2,000 of them with what is decoded took the window to some 900 MB. Going through a folder from end
 * to end has to fit, or the first ones are gone on the way back.
 */
export function roomFor(memory: number | undefined): number {
  if (memory === undefined) return 1000;
  if (memory >= 16) return 4000;
  return memory >= 8 ? 2500 : memory >= 4 ? 1000 : 500;
}

export class Recent<T> {
  private kept = new Map<string, T>();
  private room: number;
  private letGo: (held: T) => void;
  /** Goes up each time everything is let go of. */
  age = 0;

  constructor(room: number, letGo: (held: T) => void = () => {}) {
    this.room = room;
    this.letGo = letGo;
  }

  /** Whether it is here; asking for it makes it the last to go. */
  has(key: string): boolean {
    const found = this.kept.get(key);
    if (found === undefined) return false;
    this.kept.delete(key);
    this.kept.set(key, found);
    return true;
  }

  /**
   * Keeps what `make` gives, unless it is already here, and drops the oldest one when there is no room. `age` is the one
   * from when it was asked for: what was on its way while everything was let go of (a zone locked) does not get back in.
   */
  keep(key: string, age: number, make: () => T): void {
    if (age !== this.age || this.has(key)) return;
    this.kept.set(key, make());
    if (this.kept.size <= this.room) return;
    const [oldest, held] = this.kept.entries().next().value!;
    this.kept.delete(oldest);
    this.letGo(held);
  }

  clear(): void {
    this.age++;
    for (const held of this.kept.values()) this.letGo(held);
    this.kept.clear();
  }
}

/**
 * By address. A picture that some element of the page holds is drawn by any other with the same address at once and
 * without a request, so holding an element that is not on the page is enough.
 */
export const recentThumbs = new Recent<HTMLImageElement>(
  roomFor((globalThis.navigator as { deviceMemory?: number } | undefined)?.deviceMemory),
  // Without its address it holds no picture, now and not when the memory is next tidied up.
  (img) => img.removeAttribute('src'),
);

export function holder(src: string): HTMLImageElement {
  const img = new Image();
  img.src = src;
  return img;
}
