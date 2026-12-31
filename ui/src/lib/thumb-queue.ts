/**
 * Which thumbnails are asked of the service now. The first time one is seen it has to be made, so a fast scroll over a
 * big folder would leave hundreds of requests in the browser's own queue, first come first served, and what is on screen
 * would wait for all that went by. Here a few are asked for at a time, whatever is on screen goes first, and a card that
 * leaves gives up its place.
 */

/**
 * How many are asked for at once: what the service makes at a time. The browser opens six connections to it, so this also
 * leaves some free for the list itself.
 */
export const MAX_ASKED = 4;

interface Waiting<T> {
  card: T;
  grant: () => void;
}

export class ThumbQueue<T> {
  private waiting = new Set<Waiting<T>>();
  private asked = 0;
  private planned = false;
  private away: (card: T) => number;
  private room: number;

  /** `away` tells how far a card is from being on screen: 0 when it is. */
  constructor(away: (card: T) => number, room = MAX_ASKED) {
    this.away = away;
    this.room = room;
  }

  /** Asks for a turn. `grant` runs when it comes. The function returned gives the place back, in line or in turn. */
  request(card: T, grant: () => void): () => void {
    const entry = { card, grant };
    this.waiting.add(entry);
    this.plan();
    let held = true;
    return () => {
      if (!held) return;
      held = false;
      if (this.waiting.delete(entry)) return;
      this.asked--;
      this.plan();
    };
  }

  /** Once per batch: a scroll brings and takes many cards at a time, and measuring them is only right when all are placed. */
  private plan(): void {
    if (this.planned) return;
    this.planned = true;
    queueMicrotask(() => {
      this.planned = false;
      this.serve();
    });
  }

  private serve(): void {
    const free = this.room - this.asked;
    if (free <= 0 || this.waiting.size === 0) return;
    // Measured now and not when they asked, since the list has moved. The sort is stable: a tie goes to who asked first.
    const line = [...this.waiting].map((entry) => ({ entry, away: this.away(entry.card) })).sort((a, b) => a.away - b.away);
    for (const { entry } of line.slice(0, free)) {
      this.waiting.delete(entry);
      this.asked++;
      entry.grant();
    }
  }
}

/** Pixels from an element to the nearest edge of the window. */
function outside(el: Element): number {
  const box = el.getBoundingClientRect();
  return Math.max(0, -box.bottom, box.top - innerHeight, -box.right, box.left - innerWidth);
}

export const thumbQueue = new ThumbQueue<Element>(outside);
