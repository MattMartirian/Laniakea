/**
 * DEVTOOL: diagnostic overlay for drag-and-drop positioning. Off by default; Ctrl + Alt + D
 * toggles it. While it is on, every frame of a drag draws how the drop place is
 * being worked out. Nothing here runs, or is even created, while it is off.
 */
import { t } from '../i18n/index.svelte';
import { toasts } from '../state/toasts.svelte';
import { DEVTOOLS } from './index';

const KEY = 'laniakea.debugDrag';

export type Mark =
  | { kind: 'rect'; x: number; y: number; w: number; h: number; color: string; width?: number; dash?: boolean; fill?: string; label?: string }
  | { kind: 'line'; x1: number; y1: number; x2: number; y2: number; color: string; width?: number }
  | { kind: 'circle'; x: number; y: number; r: number; color: string; width?: number }
  | { kind: 'text'; x: number; y: number; text: string; color: string };

let on = DEVTOOLS && localStorage.getItem(KEY) === 'on';
let canvas: HTMLCanvasElement | null = null;
let listening = false;

export const dragDebug = {
  get on(): boolean {
    return DEVTOOLS && on;
  },
};

/** Installs the shortcut; safe to call more than once. */
export function listenForDragDebug(): void {
  if (!DEVTOOLS || listening) return;
  listening = true;
  window.addEventListener('keydown', (e) => {
    if (!(e.ctrlKey && e.altKey && e.key.toLowerCase() === 'd')) return;
    on = !on;
    localStorage.setItem(KEY, on ? 'on' : 'off');
    if (!on) clearMarks();
    toasts.show(t(on ? 'debug.drag.on' : 'debug.drag.off'));
    e.preventDefault();
  });
}

/** Draws the marks of this frame over everything, replacing the last frame's. */
export function drawMarks(marks: Mark[]): void {
  if (!DEVTOOLS || !on) return;
  if (!canvas) {
    canvas = document.createElement('canvas');
    Object.assign(canvas.style, { position: 'fixed', inset: '0', width: '100vw', height: '100vh', pointerEvents: 'none', zIndex: '9999' });
    document.body.append(canvas);
  }
  const ratio = window.devicePixelRatio || 1;
  if (canvas.width !== Math.round(innerWidth * ratio) || canvas.height !== Math.round(innerHeight * ratio)) {
    canvas.width = Math.round(innerWidth * ratio);
    canvas.height = Math.round(innerHeight * ratio);
  }
  const ctx = canvas.getContext('2d')!;
  ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
  ctx.clearRect(0, 0, innerWidth, innerHeight);
  ctx.font = '11px monospace';
  for (const m of marks) {
    ctx.setLineDash(m.kind === 'rect' && m.dash ? [6, 4] : []);
    ctx.strokeStyle = 'color' in m ? m.color : '';
    ctx.lineWidth = ('width' in m && m.width) || 1;
    if (m.kind === 'rect') {
      if (m.fill) {
        ctx.fillStyle = m.fill;
        ctx.fillRect(m.x, m.y, m.w, m.h);
      }
      ctx.strokeRect(m.x, m.y, m.w, m.h);
      if (m.label) {
        ctx.fillStyle = m.color;
        ctx.fillText(m.label, m.x + 3, m.y + 12);
      }
    } else if (m.kind === 'line') {
      ctx.beginPath();
      ctx.moveTo(m.x1, m.y1);
      ctx.lineTo(m.x2, m.y2);
      ctx.stroke();
    } else if (m.kind === 'circle') {
      ctx.beginPath();
      ctx.arc(m.x, m.y, m.r, 0, Math.PI * 2);
      ctx.stroke();
    } else {
      ctx.fillStyle = m.color;
      ctx.fillText(m.text, m.x, m.y);
    }
  }
}

export function clearMarks(): void {
  canvas?.remove();
  canvas = null;
}
