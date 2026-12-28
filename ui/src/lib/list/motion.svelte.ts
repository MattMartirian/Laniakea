/** How the cards move when the list changes: arriving, gliding to a new place, or giving way to another view. */
import { tick, untrack } from 'svelte';
import { motion } from '../motion/index.svelte';
import type { ListModel } from './model.svelte';

const EASE = 'cubic-bezier(0.22, 1, 0.36, 1)';

/** Call while the list component is being set up. */
export function listMotion(list: ListModel) {
  /** `dragging` is set while a card is being dragged: the slots then stay under the drag's control. */
  const state = { dragging: false };

  // Another view is a different set of cards, so there is nothing to glide: the whole area arrives, fading in and
  // rising a little (a fade alone when movement is off; nothing at "none").
  let shownMode = untrack(() => list.mode);
  $effect(() => {
    const now = list.mode;
    if (now === shownMode) return;
    shownMode = now;
    void tick().then(() => {
      const duration = motion.duration('view');
      if (!list.listboxEl || duration <= 0) return;
      const from = motion.allowsMovement ? { opacity: 0, transform: 'translateY(10px)' } : { opacity: 0 };
      list.listboxEl.animate([from, { opacity: 1, transform: 'none' }], { duration, easing: EASE });
    });
  });

  const cards = () => [...(list.scroller?.querySelectorAll<HTMLElement>('[id^="row-"]') ?? [])];

  /** Where every visible card is now, by item or folder id. */
  function snapshot(): Map<string, DOMRect> {
    const rects = new Map<string, DOMRect>();
    for (const el of cards()) {
      const id = list.anyIdAt(Number(el.id.slice(4)));
      if (id) rects.set(id, el.getBoundingClientRect());
    }
    return rects;
  }

  let arrival: { before: Map<string, DOMRect> | null } | null = null;

  /** A new list is on its way; `before` is where the cards that may stay are now, or null when none does. */
  function expect(before: Map<string, DOMRect> | null): void {
    arrival = { before };
  }

  /**
   * Plays the arrival of a freshly loaded list: a card that was already on screen glides from where it was, and the
   * others fade in (rising a little when movement is on), one after another over the first few cards. At "none"
   * there is nothing to play.
   */
  async function playArrival(): Promise<void> {
    const pending = arrival;
    if (!pending) return;
    arrival = null;
    await tick();
    const duration = motion.duration('view');
    if (duration <= 0) return;
    const move = motion.allowsMovement;
    let fresh = 0;
    for (const el of cards()) {
      const id = list.anyIdAt(Number(el.id.slice(4)));
      const old = id ? pending.before?.get(id) : undefined;
      if (old && move) {
        const now = el.getBoundingClientRect();
        const dx = old.left - now.left;
        const dy = old.top - now.top;
        if (Math.abs(dx) >= 0.5 || Math.abs(dy) >= 0.5) el.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'none' }], { duration, easing: EASE });
      } else if (!old) {
        const from = move ? { opacity: 0, transform: 'translateY(10px)' } : { opacity: 0 };
        el.animate([from, { opacity: 1, transform: 'none' }], { duration, easing: EASE, delay: Math.min(fresh++, 14) * 22, fill: 'backwards' });
      }
    }
  }

  /**
   * Changes the list and slides every visible card from where it was to where
   * it now is (FLIP, transform only). Safe to call again mid-slide: cards
   * start from where they are drawn, not from where they were going.
   */
  let slideCount = 0;
  async function slide(change: () => void): Promise<void> {
    const before = new Map<string, DOMRect>();
    for (const el of cards()) {
      const id = list.anyIdAt(Number(el.id.slice(4)));
      if (id) before.set(id, el.getBoundingClientRect());
    }
    for (const el of cards()) for (const a of el.getAnimations()) a.cancel();
    // The cards slide on their own; the masonry slots must not glide as well.
    if (list.scroller) list.scroller.dataset.reordering = '';
    change();
    await tick();
    const duration = motion.duration('view');
    const sliding: Animation[] = [];
    if (duration > 0) {
      for (const el of cards()) {
        const id = list.anyIdAt(Number(el.id.slice(4)));
        const old = id ? before.get(id) : undefined;
        if (!old) continue;
        const now = el.getBoundingClientRect();
        const dx = old.left - now.left;
        const dy = old.top - now.top;
        if (Math.abs(dx) < 0.5 && Math.abs(dy) < 0.5) continue;
        sliding.push(el.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'none' }], { duration, easing: EASE }));
      }
    }
    // The masonry may glide its slots again once the cards have stopped, not after a guessed time. Only the latest
    // slide clears the mark: an earlier one is cancelled by it and settles at once.
    const mine = ++slideCount;
    void Promise.allSettled(sliding.map((a) => a.finished)).then(() => {
      if (mine === slideCount && list.scroller && !state.dragging) delete list.scroller.dataset.reordering;
    });
  }

  return { state, cards, snapshot, expect, playArrival, slide };
}

export type ListMotion = ReturnType<typeof listMotion>;
