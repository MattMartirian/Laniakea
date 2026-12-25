/**
 * A list of chips that rearranges itself in one planned move. Everything is worked out first, then played:
 *
 *  1. the layout the list has now is taken (positions relative to the list itself, so the page scroll and the
 *     panels around it never count);
 *  2. the list changes (a chip came, or went: a chip that goes is lifted out of the flow by `mLeave` and fades where
 *     it stood), so the layout is already the final one;
 *  3. every chip that ended up elsewhere is moved with a transform from where it was shown to its final place (a chip
 *     that changes row fades out and in instead, so it crosses nobody), and the
 *     list keeps its old height while that happens and glides to the new one, so the panel around it never snaps.
 *
 * Animations in flight are read, cancelled and replaced, and nothing is left behind: no transform, no height.
 * With movement off (or "Ninguna") the chips simply are where they end up.
 */
import { motion } from './index.svelte';

export const FLIP_EVENT = 'laniakea-flip';
const EASING = 'cubic-bezier(0.33, 1, 0.68, 1)';
const ID = 'laniakea-flip';

type Spot = { x: number; y: number };

/** An attachment: `<ul {@attach flipList}>`. */
export function flipList(list: HTMLElement): () => void {
  let spots = new Map<Element, Spot>();
  let height = list.offsetHeight;
  let leftAt = -Infinity;
  let queued = false;

  const layout = (): Map<Element, Spot> => {
    const out = new Map<Element, Spot>();
    for (const child of Array.from(list.children) as HTMLElement[]) {
      if (child.dataset.leaving) continue;
      out.set(child, { x: child.offsetLeft, y: child.offsetTop });
    }
    return out;
  };
  spots = layout();

  /** Where a chip is drawn right now, relative to its layout place: what an animation in flight still has to cover. */
  const shift = (el: Element): Spot => {
    if (!el.getAnimations().some((a) => a.id === ID)) return { x: 0, y: 0 };
    const m = new DOMMatrix(getComputedStyle(el).transform);
    return { x: m.m41, y: m.m42 };
  };

  function run(): void {
    queued = false;
    const move = motion.allowsMovement && motion.duration('view') > 0;
    const next = layout();
    const afterLeaving = performance.now() - leftAt < 120;
    const micro = motion.duration('micro');
    const view = motion.duration('view');
    const running = list.getAnimations().some((a) => a.id === ID);
    const shownHeight = running ? list.offsetHeight : height;

    const plan: Array<[Element, Spot]> = [];
    if (move) {
      for (const [el, now] of next) {
        const was = spots.get(el);
        if (!was) continue;
        const rest = shift(el);
        const dx = was.x + rest.x - now.x;
        const dy = was.y + rest.y - now.y;
        if (Math.abs(dx) > 0.5 || Math.abs(dy) > 0.5) plan.push([el, { x: dx, y: dy }]);
      }
    }
    // The chips wait for the one that leaves, and for the ones that change row to be gone from where they were.
    const changesRow = plan.some(([, d]) => Math.abs(d.y) >= 1);
    const delay = afterLeaving || changesRow ? micro : 0;
    // Anything still playing is replaced, also for the chips that no longer need to move.
    for (const a of list.getAnimations({ subtree: true })) if (a.id === ID) a.cancel();

    const timing = { duration: view, delay, easing: EASING, fill: 'backwards' as const, id: ID };
    for (const [el, d] of plan) {
      const from = `translate(${d.x}px, ${d.y}px)`;
      if (Math.abs(d.y) < 1) {
        el.animate([{ transform: from }, { transform: 'none' }], timing);
      } else {
        // A chip that changes row would cross the others on its way: it fades out where it was, before the rest move,
        // and in where it goes, once they have arrived.
        const total = delay + view;
        el.animate(
          [
            { transform: from, opacity: 1, offset: 0 },
            { transform: from, opacity: 0, offset: micro / total },
            { transform: 'none', opacity: 0, offset: (delay + view * 0.7) / total },
            { transform: 'none', opacity: 1, offset: 1 },
          ],
          { duration: total, easing: 'linear', id: ID },
        );
      }
    }

    const finalHeight = list.offsetHeight;
    if (move && shownHeight - finalHeight > 0.5) {
      list.animate([{ minHeight: `${shownHeight}px` }, { minHeight: `${finalHeight}px` }], timing);
    }
    spots = next;
    height = finalHeight;
  }

  function plan(): void {
    if (queued) return;
    queued = true;
    queueMicrotask(run);
  }

  const onLeave = () => {
    leftAt = performance.now();
    plan();
  };
  const watcher = new MutationObserver(plan);
  watcher.observe(list, { childList: true });
  list.addEventListener(FLIP_EVENT, onLeave);
  return () => {
    watcher.disconnect();
    list.removeEventListener(FLIP_EVENT, onLeave);
  };
}
