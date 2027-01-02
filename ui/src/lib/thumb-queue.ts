/**
 * Which thumbnails are asked of the service now. The first time one is seen it has to be made, so a fast scroll over a
 * big folder would leave hundreds of requests in the browser's own queue, first come first served, and what is on screen
 * would wait for all that went by. Here a few are asked for at a time, whatever is on screen goes first, and a card that
 * leaves gives up its place.
 */

/**
 * How many are asked for at once: what the service makes at a time. The browser opens six connections to it, so this also
 * leaves one free for the list itself.
 */
export const MAX_ASKED = 5;

interface Waiting<T> {
  card: T;
  grant: () => void;
}

export class ThumbQueue<T> {
  private waiting = new Set<Waiting<T>>();
  private asked = 0;
  private held = false;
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

  /** Asks for nothing new while `held`: cards flying by are gone before their picture comes. */
  hold(held: boolean): void {
    if (this.held === held) return;
    this.held = held;
    if (!held) this.plan();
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
    if (this.held || free <= 0 || this.waiting.size === 0) return;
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

/** Pixels per millisecond from which a scroll only flies by: some fifteen screens a second. */
const FLYING = 15;
/** How long after the last fast step it counts as over, in ms. */
const LANDED = 80;

/** Holds the queue while any list of the page is scrolled too fast to look at. Returns the function that stops. */
export function holdWhileFlying(queue: { hold(held: boolean): void } = thumbQueue): () => void {
  let last: { target: EventTarget | null; top: number; at: number } | undefined;
  let landing: ReturnType<typeof setTimeout> | undefined;
  const onScroll = (event: Event) => {
    if (!(event.target instanceof Element)) return;
    const now = { target: event.target, top: event.target.scrollTop, at: event.timeStamp };
    const before = last;
    last = now;
    // A first step, or one after a rest, has no speed: a jump of the scrollbar lands where it is looked at.
    if (before?.target !== now.target || now.at - before.at > LANDED) return;
    const speed = Math.abs(now.top - before.top) / Math.max(1, now.at - before.at);
    if (speed < FLYING) return;
    queue.hold(true);
    clearTimeout(landing);
    landing = setTimeout(() => queue.hold(false), LANDED);
  };
  // Scrolling does not bubble, but it can be caught on its way down.
  document.addEventListener('scroll', onScroll, { capture: true, passive: true });
  return () => {
    document.removeEventListener('scroll', onScroll, { capture: true });
    clearTimeout(landing);
    queue.hold(false);
  };
}
