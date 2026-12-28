/** Picking many items in one stroke. */
import { selection } from '../state/selection.svelte';
import type { ListModel } from './model.svelte';

export function listSwipe(list: ListModel) {
  // A drag with Ctrl held picks (or, from a picked item, drops) every item the pointer passes over.
  /** The click that follows a swipe must not toggle the item the swipe ended on. */
  const state = { swiped: false };

  function startSwipe(event: PointerEvent, source: HTMLElement): void {
    const first = list.idAt(Number(source.id.slice(4)));
    if (!first) return;
    const on = !selection.ids.has(first);
    const seenIds = new Set<string>();
    const apply = (element: Element | null): void => {
      const row = element?.closest<HTMLElement>('[id^="row-"]');
      if (!row || !list.scroller?.contains(row)) return;
      const index = Number(row.id.slice(4));
      const id = list.idAt(index);
      if (!id || seenIds.has(id)) return;
      seenIds.add(id);
      selection.setMany([id], on);
      selection.anchor = index;
      list.active = index;
    };
    apply(source);
    const move = (e: PointerEvent): void => {
      if (e.pointerId !== event.pointerId) return;
      if (Math.hypot(e.clientX - event.clientX, e.clientY - event.clientY) > 3) state.swiped = true;
      apply(document.elementFromPoint(e.clientX, e.clientY));
    };
    const noText = (e: Event): void => e.preventDefault();
    const end = (): void => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', end);
      window.removeEventListener('pointercancel', end);
      document.removeEventListener('selectstart', noText);
      // A click arrives right after the release; a plain Ctrl+click without a swipe is left to it.
      setTimeout(() => (state.swiped = false), 0);
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', end);
    window.addEventListener('pointercancel', end);
    document.addEventListener('selectstart', noText);
    event.preventDefault();
  }

  return { state, startSwipe };
}
