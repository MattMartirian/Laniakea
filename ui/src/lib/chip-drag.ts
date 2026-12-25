/**
 * Dragging a tag chip onto a zone, with the look and the physics of dragging files in the main view: a lifted
 * copy that follows the pointer on a spring, a lit target under it, and a settle that shrinks into the target on a
 * drop or glides back on a cancel. The page marks drop targets with `data-drop-zone="<zone>"`.
 */
import { motion } from './motion/index.svelte';

const DRAG_START = 6;
const LIFTED = 0.6;

export type DropKind = 'ok' | 'already' | 'locked';

export interface ChipDrag {
  /** What dropping here would do: `ok` sends the tag there, the others only say why not. */
  decide: (zone: string) => DropKind;
  drop: (zone: string) => void | Promise<void>;
  /** A drop that cannot happen, and the reason. */
  refuse: (kind: Exclude<DropKind, 'ok'>) => void;
}

/** Starts following the pointer for a press on `chip`; the copy appears once it has moved a few pixels. */
export function dragChip(event: PointerEvent, chip: HTMLElement, how: ChipDrag): void {
  if (event.button !== 0 || event.pointerType === 'touch' || document.body.classList.contains('dragging-items')) return;
  const [startX, startY] = [event.clientX, event.clientY];
  const box = chip.getBoundingClientRect();
  const grab = { x: startX - box.left, y: startY - box.top };
  const lively = motion.duration('view') > 0;
  const body = { x: box.left, y: box.top, vx: 0, vy: 0, scale: 1, scaleV: 0, fade: 1 };
  let aim = { x: box.left, y: box.top, scale: LIFTED, fade: 1 };
  let point = { x: startX, y: startY };
  let ghost: HTMLElement | null = null;
  let target: HTMLElement | null = null;
  let settling = false;
  let settleUntil = 0;
  let frame = 0;
  let last = performance.now();

  const zoneAt = (): HTMLElement | null => {
    const el = document.elementFromPoint(point.x, point.y);
    return el instanceof Element ? el.closest<HTMLElement>('[data-drop-zone]') : null;
  };

  const light = (next: HTMLElement | null) => {
    if (next === target) return;
    target?.removeAttribute('data-drop-active');
    target?.removeAttribute('data-drop-denied');
    target = next;
    if (!next) return;
    next.setAttribute(how.decide(next.dataset.dropZone!) === 'ok' ? 'data-drop-active' : 'data-drop-denied', '');
  };

  const spring = (now: number) => {
    const dt = Math.min(0.032, (now - last) / 1000);
    last = now;
    if (!ghost) return;
    if (!settling) aim = { ...aim, x: point.x - grab.x, y: point.y - grab.y };
    if (lively) {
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
      body.fade += (aim.fade - body.fade) * Math.min(1, dt * (settling ? 18 : 12));
    } else {
      Object.assign(body, { x: aim.x, y: aim.y, scale: aim.scale, fade: aim.fade, vx: 0, vy: 0 });
    }
    ghost.style.transform = `translate3d(${body.x}px, ${body.y}px, 0) scale(${body.scale})`;
    ghost.style.opacity = String(Math.max(0, Math.min(1, body.fade)));
  };

  const finish = () => {
    ghost?.remove();
    ghost = null;
    light(null);
    document.body.classList.remove('dragging-items');
    chip.style.removeProperty('opacity');
  };

  const loop = (now: number) => {
    if (!ghost) return;
    spring(now);
    if (!settling) light(zoneAt());
    const arrived =
      Math.hypot(aim.x - body.x, aim.y - body.y) < 0.5 &&
      Math.abs(body.vx) + Math.abs(body.vy) < 6 &&
      Math.abs(aim.scale - body.scale) < 0.01 &&
      Math.abs(aim.fade - body.fade) < 0.03;
    if (settling && (arrived || now > settleUntil)) return finish();
    frame = requestAnimationFrame(loop);
  };

  const settle = (to: { x: number; y: number }, scale: number, fade: number) => {
    settling = true;
    ghost?.classList.add('settling');
    aim = { x: to.x, y: to.y, scale, fade };
    settleUntil = performance.now() + 4000;
  };

  const begin = () => {
    const copy = chip.cloneNode(true) as HTMLElement;
    copy.removeAttribute('id');
    ghost = document.createElement('div');
    ghost.className = 'drag-ghost-card';
    Object.assign(ghost.style, { width: `${box.width}px`, height: `${box.height}px`, transformOrigin: `${grab.x}px ${grab.y}px` });
    ghost.append(copy);
    // Inside the dialog when there is one: a modal dialog sits in the top layer, above anything in the body.
    (chip.closest('dialog') ?? document.body).append(ghost);
    document.body.classList.add('dragging-items');
    // The chip stays in its place, dimmed, like the card a file leaves behind.
    chip.style.opacity = '0.4';
    last = performance.now();
    frame = requestAnimationFrame(loop);
  };

  const stop = () => {
    window.removeEventListener('pointermove', move);
    window.removeEventListener('pointerup', up);
    window.removeEventListener('keydown', key, true);
  };

  const swallowClick = () => {
    // The click that ends a drag must not press anything under the pointer.
    const swallow = (c: Event) => c.stopPropagation();
    window.addEventListener('click', swallow, { capture: true, once: true });
    setTimeout(() => window.removeEventListener('click', swallow, true), 0);
  };

  const move = (e: PointerEvent) => {
    point = { x: e.clientX, y: e.clientY };
    if (!ghost && Math.hypot(point.x - startX, point.y - startY) >= DRAG_START) begin();
  };

  const up = () => {
    stop();
    if (!ghost) return;
    swallowClick();
    const zone = zoneAt();
    const kind = zone ? how.decide(zone.dataset.dropZone!) : null;
    if (zone && kind === 'ok') {
      const r = zone.getBoundingClientRect();
      settle({ x: r.left + r.width / 2 - box.width / 2, y: r.top + 24 - box.height / 2 }, 0.25, 0);
      void how.drop(zone.dataset.dropZone!);
      return;
    }
    if (zone && kind && kind !== 'ok') how.refuse(kind);
    settle({ x: box.left, y: box.top }, 1, 1);
  };

  const key = (e: KeyboardEvent) => {
    if (e.key !== 'Escape') return;
    e.stopPropagation();
    stop();
    if (!ghost) return;
    swallowClick();
    settle({ x: box.left, y: box.top }, 1, 1);
  };

  window.addEventListener('pointermove', move);
  window.addEventListener('pointerup', up);
  window.addEventListener('keydown', key, true);
  void frame;
}
