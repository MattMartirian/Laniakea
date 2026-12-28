/** Placing items and folders by hand: where a drop would land, moving them there on screen, and saving the order. */
import { tick } from 'svelte';
import { api } from '../api';
import type { FolderSlot } from '../api/types';
import { errorText } from '../library-actions';
import { library } from '../state/library.svelte';
import { selection } from '../state/selection.svelte';
import { thumbLog } from '../state/thumblog.svelte';
import { toasts } from '../state/toasts.svelte';
import { view } from '../state/view.svelte';
import type { ListMotion } from './motion.svelte';
import type { ListModel } from './model.svelte';

export function listReorder(list: ListModel, moves: ListMotion) {
  /** The first item entry after `index` that is not being moved, as an id; null when none (the end). */
  function nextStayingId(index: number, moving: Set<string>): string | null | undefined {
    for (let i = index + 1; i < list.count; i++) {
      const data = list.entry(i);
      if (data.type === 'loading') return undefined;
      if (data.type === 'item' && !moving.has(data.item.id)) return data.item.id;
      if (data.type === 'folder' && list.among && !moving.has(data.folder.id)) return data.folder.id;
    }
    return null;
  }

  /** Before which item a drop at the pointer would place the moving ones; undefined when not over a card. */
  function reorderTarget(
    el: Element | null,
    x: number,
    y: number,
    moving: Set<string>,
    current?: string | null,
  ): string | null | undefined {
    if (list.mode === 'masonry' && list.viewRef?.dropBefore) return masonryTarget(x, y, moving, current);
    const hit = el?.closest('[id^="row-"]');
    if (!hit || !list.scroller?.contains(hit)) return undefined;
    const index = Number(hit.id.slice(4));
    const data = list.entry(index);
    const id = list.anyIdAt(index);
    if (id === undefined || (data.type === 'folder' && !list.among) || moving.has(id)) return undefined;
    const box = hit.getBoundingClientRect();
    // Sticky: the split between "before" and "after" this card moves a fifth of the card toward the side it is on now, so
    // the card does not flip sides each time the others make room and slide under the pointer.
    const size = list.rowsMode ? box.height : box.width;
    const mid = (list.rowsMode ? box.top + box.height / 2 : box.left + box.width / 2) + (current === id ? 0.2 * size : -0.2 * size);
    const first = (list.rowsMode ? y : x) < mid;
    return first ? id : nextStayingId(index, moving);
  }

  /**
   * In masonry the place follows from the order, so ask the layout where the
   * dragged cards would land for each place in the order and take the one under
   * the pointer. Stays where it is unless another place is clearly closer.
   */
  function masonryTarget(x: number, y: number, moving: Set<string>, current?: string | null): string | null | undefined {
    const entries = new Set<number>();
    for (let i = 0; i < list.count; i++) {
      const id = list.anyIdAt(i);
      if (id !== undefined && moving.has(id)) entries.add(i);
    }
    const hit = list.viewRef?.dropBefore?.(x, y, entries);
    if (!hit) return undefined;
    // A fifth of a card's width: hysteresis against hopping between two places that are about as good.
    if (hit.gain < (list.sized.minColumn || 120) * 0.2) return current;
    let before = hit.before;
    // Folders only count as places when the user may put things among them.
    while (before < list.count && !list.among && list.entry(before).type === 'folder') before++;
    while (before < list.count && moving.has(list.anyIdAt(before) ?? '')) before++;
    if (before >= list.count) return null;
    return list.anyIdAt(before);
  }

  /** The id right after the last of `moving` in the entries now, folders included; null at the end, undefined when unknown. */
  function placedBeforeAmong(moving: Set<string>): string | null | undefined {
    let last = -1;
    for (let i = 0; i < list.count; i++) if (list.anyIdAt(i) !== undefined && moving.has(list.anyIdAt(i)!)) last = i;
    if (last < 0) return undefined;
    return last + 1 >= list.count ? null : list.anyIdAt(last + 1);
  }

  /**
   * Puts the moving entries (items and folders) right before `before` in the
   * entries as laid out: reorders the loaded items and rederives where each
   * folder sits. Returns false when something involved is not loaded.
   */
  function placeAmong(moving: Set<string>, before: string | null): boolean {
    const tokens: { id: string; item: number }[] = [];
    for (let i = 0; i < list.count; i++) {
      const data = list.entry(i);
      if (data.type === 'folder') tokens.push({ id: data.folder.id, item: -1 });
      else tokens.push({ id: data.type === 'item' ? data.item.id : `#${list.itemIndex(i)}`, item: list.itemIndex(i) });
    }
    const taken = tokens.filter((t) => moving.has(t.id));
    if (taken.length !== moving.size) return false;
    if (before !== null && !tokens.some((t) => t.id === before)) return false;
    const rest = tokens.filter((t) => !moving.has(t.id));
    const at = before === null ? rest.length : rest.findIndex((t) => t.id === before);
    rest.splice(at < 0 ? rest.length : at, 0, ...taken);
    const order = rest.filter((t) => t.item >= 0).map((t) => t.item);
    if (list.shapes.length === list.loaded.length) list.shapes = Float32Array.from(order, (i) => list.shapes[i]);
    list.loaded = order.map((i) => list.loaded[i]);
    let items = 0;
    const nextSlots: FolderSlot[] = [];
    for (const t of rest) {
      if (t.item < 0) nextSlots.push({ id: t.id, slot: items });
      else items++;
    }
    list.slots = nextSlots;
    return true;
  }

  /** Puts the moving items right before `before` in the loaded list and shapes. Returns false when some are not loaded. */
  function placeLocally(moving: Set<string>, before: string | null): boolean {
    thumbLog.add('REORDER', { moving: [...moving].map((id) => id.slice(0, 6)), before: before?.slice(0, 6) ?? 'end', first: list.loaded.slice(0, 4).map((i) => i?.id.slice(0, 6)) });
    const places = list.loaded.map((_, i) => i);
    const isMoving = (i: number) => !!list.loaded[i] && moving.has(list.loaded[i]!.id);
    const taken = places.filter(isMoving);
    if (taken.length !== moving.size) return false;
    if (before !== null && !list.loaded.some((i) => i?.id === before)) return false;
    const rest = places.filter((i) => !isMoving(i));
    const at = before === null ? rest.length : rest.findIndex((i) => list.loaded[i]?.id === before);
    rest.splice(at < 0 ? rest.length : at, 0, ...taken);
    if (list.shapes.length === list.loaded.length) list.shapes = Float32Array.from(rest, (i) => list.shapes[i]);
    list.loaded = rest.map((i) => list.loaded[i]);
    return true;
  }

  /** The id right after the last of `moving` in the list now: where they were put. */
  function placedBefore(moving: Set<string>): string | null | undefined {
    let last = -1;
    list.loaded.forEach((item, i) => {
      if (item && moving.has(item.id)) last = i;
    });
    if (last < 0) return undefined;
    if (last + 1 >= list.loaded.length) return null;
    return list.loaded[last + 1]?.id;
  }

  /** Saves a move made among the items and folders; the view then keeps its folders where the user put them. */
  async function saveAmong(ids: string[], before: string | null | undefined, pin: string[] | null): Promise<void> {
    try {
      if (before === undefined) await library.refresh();
      else {
        if (pin) await api.reorderItems(library.currentId, pin, null);
        await api.reorderItems(library.currentId, ids, before);
      }
      if (view.folders !== 'among' && before !== undefined) view.setFolders('among');
    } catch (err) {
      toasts.show(errorText(err));
      await library.refresh();
    }
    list.forceAmong = false;
  }

  async function saveOrder(ids: string[], before: string | null | undefined): Promise<void> {
    try {
      if (before === undefined) await library.refresh();
      else await api.reorderItems(library.currentId, ids, before);
    } catch (err) {
      toasts.show(errorText(err));
      await library.refresh();
    }
  }

  /** Keyboard move (Alt + arrows): in place, slid, then saved. */
  async function reorder(ids: string[], before: string | null): Promise<void> {
    const ordered = list.inListOrder(ids);
    const moving = new Set(ids);
    let known = false;
    await moves.slide(() => (known = placeLocally(moving, before)));
    await saveOrder(ordered.length > 0 ? ordered : ids, known ? before : undefined);
  }

  /** Why the order cannot be changed here, as a message key. */
  function reorderHint(): string {
    if (list.zone !== 'public' || list.locked) return 'list.reorder.zone';
    return 'list.reorder.manual';
  }

  /** Alt + arrows: one place earlier or later, the keyboard way of dragging. */
  function nudge(delta: -1 | 1): void {
    if (!list.reorderable) return;
    const ids = selection.size > 0 ? list.inListOrder([...selection.ids]) : list.inListOrder(list.idAt(list.active) ? [list.idAt(list.active)!] : []);
    if (ids.length === 0) return;
    const moving = new Set(ids);
    const places = ids.map((id) => list.entryOfItem(list.loaded.findIndex((i) => i?.id === id)));
    let before: string | null | undefined;
    if (delta === -1) {
      const data = list.entry(Math.min(...places) - 1);
      if (data.type !== 'item') return;
      before = data.item.id;
    } else {
      const next = Math.max(...places) + 1;
      if (next >= list.count || list.entry(next).type !== 'item') return;
      before = nextStayingId(next, moving);
      if (before === undefined) return;
    }
    void reorder(ids, before);
    list.active = Math.max(0, Math.min(list.count - 1, list.active + delta));
    void tick().then(() => list.viewRef?.ensureVisible(list.active));
  }

  return { reorderTarget, placeAmong, placeLocally, placedBefore, placedBeforeAmong, saveAmong, saveOrder, reorderHint, nudge };
}

export type ListReorder = ReturnType<typeof listReorder>;
