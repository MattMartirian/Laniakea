/** Dragging a card with the pointer: to a new place in the list, or into a folder. */
import { DEVTOOLS } from '../devtools';
import { clearMarks, dragDebug, drawMarks, listenForDragDebug } from '../devtools/drag-debug';
import { t } from '../i18n/index.svelte';
import { dragOut, itemLabel, mayListProtected, moveInto } from '../library-actions';
import { motion } from '../motion/index.svelte';
import { library } from '../state/library.svelte';
import { selection } from '../state/selection.svelte';
import { toasts } from '../state/toasts.svelte';
import { guardOf } from '../zones';
import { dragMarks } from './drag-marks';
import type { ListModel } from './model.svelte';
import type { ListMotion } from './motion.svelte';
import type { ListReorder } from './reorder';

/** How far the pointer travels before a press becomes a drag. */
const DRAG_START = 6;
/** How close to the edge of the list a drag scrolls it. */
const EDGE = 48;

/** Whether a point is past the window's own edge: a card let go there was meant for somewhere else. */
const outside = (p: { x: number; y: number }): boolean => p.x < 0 || p.y < 0 || p.x >= window.innerWidth || p.y >= window.innerHeight;

/** `startSwipe` takes over a drag that starts with Ctrl held. */
export function listDrag(list: ListModel, moves: ListMotion, order: ListReorder, startSwipe: (event: PointerEvent, source: HTMLElement) => void) {
  if (DEVTOOLS) listenForDragDebug();

  /**
   * Press, hold and move on a card: a lifted copy follows the pointer on a
   * spring (a little late, leaning into the motion) while the others make
   * room where it would land, so a drop needs no further reshuffle. Nothing
   * is selected by dragging.
   */
  function startDrag(event: PointerEvent): void {
    if (event.button !== 0 || event.pointerType === 'touch' || moves.state.dragging) return;
    const target = event.target as Element;
    const source = target.closest<HTMLElement>('[id^="row-"]');
    if (!source || !list.scroller?.contains(source) || target.closest('button, input, a')) return;
    const sourceId = list.anyIdAt(Number(source.id.slice(4)));
    if (!sourceId) return;
    if (event.ctrlKey || event.metaKey) {
      if (list.entry(Number(source.id.slice(4))).type === 'item') startSwipe(event, source);
      return;
    }
    // A folder can be dragged to another place among the items, not into another folder.
    const sourceIsFolder = list.entry(Number(source.id.slice(4))).type === 'folder';
    if (sourceIsFolder && (!list.reorderable || !library.current)) return;
    const [startX, startY] = [event.clientX, event.clientY];
    const box = source.getBoundingClientRect();
    const grab = { x: startX - box.left, y: startY - box.top };
    const lively = motion.duration('view') > 0;

    let ghost: HTMLElement | null = null;
    let ids: string[] = [];
    let moving = new Set<string>();
    let original: { loaded: ListModel['loaded']; shapes: ListModel['shapes']; slots: ListModel['slots'] } | null = null;
    let point = { x: startX, y: startY };
    let folderEl: Element | null = null;
    let placed: string | null | undefined;
    /** Folders that sat after the items: pinned there first, so that moving one leaves the others at the end. */
    let pinFolders: string[] | null = null;
    let decidedAt = 0;
    let decidedPoint: { x: number; y: number } | null = null;
    let frame = 0;
    // The copy's own motion: position, velocity, lean and size, each on a spring.
    const body = { x: box.left, y: box.top, vx: 0, vy: 0, lean: 0, scale: 1, scaleV: 0, fade: 1, w: box.width, h: box.height };
    // Cards shrink to a small chip under the pointer, so the gap they leave stays in view; rows only lift a touch.
    const lifted = list.rowsMode ? 1 : 0.45;
    let aim = { x: box.left, y: box.top, scale: lifted, fade: 1, w: box.width, h: box.height };
    let last = performance.now();
    let settling: 'drop' | 'cancel' | null = null;
    let settleUntil = 0;
    let glide: { from: { x: number; y: number }; at: number } | null = null;

    const mark = () => {
      for (const el of moves.cards()) {
        const id = list.anyIdAt(Number(el.id.slice(4)));
        if (id && moving.has(id)) el.setAttribute('data-moving', '');
        else el.removeAttribute('data-moving');
      }
    };
    const unmark = () => moves.cards().forEach((el) => el.removeAttribute('data-moving'));

    /** Where the dragged card is drawn right now, slide included. */
    const landing = () => {
      const card = moves.cards().find((el) => list.anyIdAt(Number(el.id.slice(4))) === sourceId);
      // The card itself, as drawn: still sliding into place if a reorder is under way.
      return card?.getBoundingClientRect() ?? null;
    };
    let settleTo: 'slot' | 'folder' = 'slot';
    let lastRect = { x: box.left, y: box.top, w: box.width, h: box.height };

    const spring = (now: number) => {
      const dt = Math.min(0.032, (now - last) / 1000);
      last = now;
      if (!ghost) return;
      if (!settling) aim = { ...aim, x: point.x - grab.x, y: point.y - grab.y };
      else {
        // Re-aimed every frame at the place as it is now, so a reflow retargets the landing instead of cutting it short.
        if (settleTo === 'folder' && folderEl?.isConnected) {
          const r = folderEl.getBoundingClientRect();
          lastRect = { x: r.left + r.width / 2 - box.width / 2, y: r.top + r.height / 2 - box.height / 2, w: box.width, h: box.height };
        } else if (settleTo === 'slot') {
          const r = landing();
          if (r) lastRect = { x: r.left, y: r.top, w: r.width, h: r.height };
        }
        aim = { ...aim, ...lastRect };
      }
      if (list.rowsMode) {
        // Rows are not lifted: they follow the pointer, and on a drop just glide to their place.
        if (!settling) Object.assign(body, { x: aim.x, y: aim.y });
        else {
          if (!glide) glide = { from: { x: body.x, y: body.y }, at: now };
          const p = lively ? Math.min(1, (now - glide.at) / 200) : 1;
          const e = 1 - (1 - p) ** 3;
          body.x = glide.from.x + (aim.x - glide.from.x) * e;
          body.y = glide.from.y + (aim.y - glide.from.y) * e;
        }
        Object.assign(body, { scale: 1, lean: 0, vx: 0, vy: 0 });
      } else if (lively) {
        // Close to critically damped: weight and lag, hardly any bounce.
        const k = settling ? 760 : 420;
        const c = settling ? 55 : 38;
        for (let t = 0; t < dt; t += 0.004) {
          const h = Math.min(0.004, dt - t);
          body.vx += (k * (aim.x - body.x) - c * body.vx) * h;
          body.vy += (k * (aim.y - body.y) - c * body.vy) * h;
          body.x += body.vx * h;
          body.y += body.vy * h;
          body.scaleV += ((settling ? 520 : 300) * (aim.scale - body.scale) - (settling ? 46 : 36) * body.scaleV) * h;
          body.scale += body.scaleV * h;
        }
        // Close to its place the copy rides it: no tail to wait out, and a scroll or reflow is followed at once.
        if (settling && Math.hypot(aim.x - body.x, aim.y - body.y) < 5 && Math.hypot(body.vx, body.vy) < 200) {
          const pull = Math.min(1, dt * 40);
          body.x += (aim.x - body.x) * pull;
          body.y += (aim.y - body.y) * pull;
          body.vx *= 1 - pull;
          body.vy *= 1 - pull;
        }
        const lean = Math.max(-6, Math.min(6, body.vx * 0.005));
        body.lean += (lean - body.lean) * Math.min(1, dt * 12);
      } else {
        Object.assign(body, { x: aim.x, y: aim.y, scale: aim.scale, lean: 0, vx: 0, vy: 0 });
      }
      // Size follows the place it is going to, so a zoom or reflow never leaves a jump at the end.
      const sizeStep = lively ? Math.min(1, dt * (settling ? 18 : 11)) : 1;
      body.w += ((settling ? aim.w : box.width) - body.w) * sizeStep;
      body.h += ((settling ? aim.h : box.height) - body.h) * sizeStep;
      ghost.style.width = `${body.w}px`;
      ghost.style.height = `${body.h}px`;
      ghost.style.transform = `translate3d(${body.x}px, ${body.y}px, 0) rotate(${body.lean}deg) scale(${body.scale})`;
      body.fade += (aim.fade - body.fade) * (lively ? Math.min(1, dt * (settling ? 18 : 12)) : 1);
      ghost.style.opacity = String(body.fade);
    };

    const place = () => {
      const under = document.elementFromPoint(point.x, point.y);
      const next = under?.closest('[data-drop-folder]') ?? null;
      const usable = !sourceIsFolder && next && next.getAttribute('data-drop-folder') !== library.currentId ? next : null;
      if (usable !== folderEl) {
        folderEl?.removeAttribute('data-drop-active');
        usable?.setAttribute('data-drop-active', '');
        folderEl = usable;
      }
      const now = performance.now();
      if (usable || !list.reorderable || now - decidedAt < 70) return;
      // Once the others have made room, wait for the pointer to really move before choosing again.
      if (decidedPoint && Math.hypot(point.x - decidedPoint.x, point.y - decidedPoint.y) < 14) return;
      const before = order.reorderTarget(under, point.x, point.y, moving, placed);
      if (before === undefined || before === placed) return;
      decidedAt = now;
      decidedPoint = { ...point };
      placed = before;
      void moves.slide(() => void (list.among ? order.placeAmong(moving, before) : order.placeLocally(moving, before)));
    };

    const loop = (now: number) => {
      if (!ghost) return;
      if (!settling && list.scroller) {
        const view = list.scroller.getBoundingClientRect();
        if (point.y < view.top + EDGE) list.scroller.scrollTop -= 14;
        else if (point.y > view.bottom - EDGE) list.scroller.scrollTop += 14;
        place();
      }
      spring(now);
      mark();
      if (DEVTOOLS && dragDebug.on) drawMarks(dragMarks(list, moves.cards(), point, decidedPoint, moving, placed));
      // Done only on arrival: in place, at rest, at its own size and upright. The time limit is a safety net, not a cut.
      const arrived =
        Math.hypot(aim.x - body.x, aim.y - body.y) < 0.2 &&
        Math.abs(body.vx) + Math.abs(body.vy) < 6 &&
        (list.rowsMode || Math.abs(aim.scale - body.scale) < 0.01) &&
        Math.abs(aim.fade - body.fade) < 0.03 &&
        Math.abs(aim.w - body.w) + Math.abs(aim.h - body.h) < 1 &&
        Math.abs(body.lean) < 0.05;
      // Never hand over while the real card is still sliding: it would jump when the copy goes.
      const sliding = moves.cards().some((el) => list.anyIdAt(Number(el.id.slice(4))) === sourceId && el.getAnimations().some((a) => !(a instanceof CSSTransition)));
      const done = settling && ((arrived && !sliding) || now > settleUntil);
      if (done) return finish();
      frame = requestAnimationFrame(loop);
    };

    /** A faint ring that swells a few pixels and fades where a card has just landed. */
    const ripple = () => {
      const rect = landing();
      if (!rect || list.rowsMode || settling !== 'drop' || folderEl || motion.duration('view') === 0) return;
      const ring = document.createElement('div');
      ring.className = 'landing-ripple';
      Object.assign(ring.style, { left: `${rect.left}px`, top: `${rect.top}px`, width: `${rect.width}px`, height: `${rect.height}px` });
      document.body.append(ring);
      ring.animate(
        [
          { opacity: 0.45, transform: 'scale(1)' },
          { opacity: 0, transform: `scale(${1 + 14 / Math.max(rect.width, 80)}, ${1 + 14 / Math.max(rect.height, 80)})` },
        ],
        { duration: motion.duration('view') * 3, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' },
      ).finished.then(() => ring.remove(), () => ring.remove());
    };

    const finish = () => {
      // Hand over in one frame: the real card appears fully, with no fade, outline or shadow change of its own.
      const real = moves.cards().find((el) => list.anyIdAt(Number(el.id.slice(4))) === sourceId);
      if (real && settling === 'drop') real.style.transition = 'none';
      ripple();
      ghost?.remove();
      ghost = null;
      unmark();
      if (real) {
        void real.offsetWidth;
        real.style.transition = '';
      }
      folderEl?.removeAttribute('data-drop-active');
      if (DEVTOOLS) clearMarks();
      document.body.classList.remove('dragging-items');
      moves.state.dragging = false;
      if (list.scroller) delete list.scroller.dataset.reordering;
    };

    const begin = () => {
      moves.state.dragging = true;
      // The whole selection travels when the grabbed card is in it; otherwise just the card. The selection itself stays as it was.
      ids = !sourceIsFolder && selection.ids.has(sourceId) ? list.inListOrder([...selection.ids]) : [sourceId];
      moving = new Set(ids);
      original = { loaded: list.loaded, shapes: list.shapes, slots: list.slots };
      const foldersWereLast = list.foldersLast;
      const folderIdsAtStart = list.folders.map((f) => f.id);
      if (sourceIsFolder && !list.among) {
        // Lay the folders out as they are now, so the dragged one can leave its place.
        list.slots = list.folders.map((f) => ({ id: f.id, slot: list.foldersLast ? list.total : 0 }));
        list.forceAmong = true;
      }
      pinFolders = foldersWereLast ? folderIdsAtStart : null;
      placed = list.among ? order.placedBeforeAmong(moving) : order.placedBefore(moving);
      const copy = source.cloneNode(true) as HTMLElement;
      copy.removeAttribute('id');
      copy.querySelectorAll('[id]').forEach((el) => el.removeAttribute('id'));
      copy.removeAttribute('data-moving');
      ghost = document.createElement('div');
      ghost.className = 'drag-ghost-card';
      Object.assign(ghost.style, {
        width: `${box.width}px`,
        height: `${box.height}px`,
        // Shrinks and grows around the spot that was grabbed.
        transformOrigin: `${grab.x}px ${grab.y}px`,
      });
      ghost.append(copy);
      if (ids.length > 1) {
        const badge = document.createElement('span');
        badge.className = 'drag-badge';
        badge.textContent = String(ids.length);
        ghost.append(badge);
      }
      document.body.append(ghost);
      document.body.classList.add('dragging-items');
      if (list.scroller) list.scroller.dataset.reordering = '';
      last = performance.now();
      frame = requestAnimationFrame(loop);
    };

    const settle = (kind: 'drop' | 'cancel', to: { x: number; y: number }, fade = 1, scale = 1) => {
      settling = kind;
      // The lift shadow melts away on the way down, so the copy matches the card it lands on.
      ghost?.classList.add('settling');
      aim = { ...aim, x: to.x, y: to.y, scale, fade };
      settleUntil = performance.now() + 4000;
    };

    const stop = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
      window.removeEventListener('keydown', key, true);
    };

    const move = (e: PointerEvent) => {
      point = { x: e.clientX, y: e.clientY };
      if (!ghost && Math.hypot(point.x - startX, point.y - startY) >= DRAG_START) begin();
    };

    const up = () => {
      stop();
      if (!ghost) return;
      // The click that ends a drag must not select or open anything.
      const swallow = (c: Event) => c.stopPropagation();
      window.addEventListener('click', swallow, { capture: true, once: true });
      setTimeout(() => window.removeEventListener('click', swallow, true), 0);
      if (outside(point)) {
        giveBack();
        if (sourceIsFolder) return;
        const items = ids.map((id) => list.loaded.find((item) => item?.id === id));
        // The least visible zone among them. One that is not loaded counts as protected where there can be some.
        const zones = items.map((item) => (item ? guardOf(item) : mayListProtected() ? 'private' : 'public'));
        dragOut(ids, zones.find((z) => z === 'hidden') ?? zones.find((z) => z !== 'public') ?? 'public', items.length === 1 && items[0] ? itemLabel(items[0]) : undefined);
        return;
      }
      const folder = folderEl?.getAttribute('data-drop-folder');
      // Dropped on the folder they already sit in: say so and send the copy back to where it was picked up.
      if (folder && ids.every((id) => list.loaded.find((item) => item?.id === id)?.folderId === folder)) {
        toasts.show(t('move.already', { count: ids.length }));
        list.forceAmong = false;
        settle('cancel', { x: box.left, y: box.top });
        return;
      }
      if (folder) {
        settleTo = 'folder';
        const rect = folderEl!.getBoundingClientRect();
        settle('drop', { x: rect.left + rect.width / 2 - box.width / 2, y: rect.top + rect.height / 2 - box.height / 2 }, 0, 0.25);
        void moveInto(ids, folder);
        return;
      }
      // Already in place: just settle into the gap.
      // Dropped in the list without a way to keep the new place: say why instead of just sliding back.
      if (!list.reorderable) toasts.show(t(order.reorderHint()));
      const after = list.among ? order.placedBeforeAmong(moving) : order.placedBefore(moving);
      const unchanged =
        original &&
        original.loaded.every((item, i) => item?.id === list.loaded[i]?.id) &&
        original.slots.length === list.slots.length &&
        original.slots.every((s, i) => s.id === list.slots[i].id && s.slot === list.slots[i].slot);
      if (list.reorderable && !unchanged) void (list.among ? order.saveAmong(sourceIsFolder ? ids : list.inListOrder(ids), after, pinFolders) : order.saveOrder(list.inListOrder(ids), after));
      else list.forceAmong = false;
      const rect = landing() ?? box;
      settle('drop', { x: rect.left, y: rect.top });
    };

    /** Everything goes back where it was, the copy included. */
    const giveBack = () => {
      if (original && original.loaded.some((item, i) => item?.id !== list.loaded[i]?.id)) {
        const back = original;
        void moves.slide(() => {
          list.loaded = back.loaded;
          list.shapes = back.shapes;
          list.slots = back.slots;
        });
      }
      list.forceAmong = false;
      settle('cancel', { x: box.left, y: box.top });
    };

    const key = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.stopPropagation();
      stop();
      if (!ghost) return;
      const swallow = (c: Event) => c.stopPropagation();
      window.addEventListener('click', swallow, { capture: true, once: true });
      setTimeout(() => window.removeEventListener('click', swallow, true), 0);
      giveBack();
    };

    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
    window.addEventListener('keydown', key, true);
  }

  return startDrag;
}
