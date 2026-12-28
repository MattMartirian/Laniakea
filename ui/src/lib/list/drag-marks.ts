import type { Mark } from '../devtools/drag-debug';
import type { ListModel } from './model.svelte';

/** What the diagnostic overlay shows for one frame of a drag: cards, tolerance zones, candidate places and the pointer. */
export function dragMarks(list: ListModel, cards: HTMLElement[], point: { x: number; y: number }, decidedPoint: { x: number; y: number } | null, moving: Set<string>, placed: string | null | undefined): Mark[] {
  const marks: Mark[] = [];
  for (const el of cards) {
    const r = el.getBoundingClientRect();
    const id = list.anyIdAt(Number(el.id.slice(4)));
    const mine = id !== undefined && moving.has(id);
    marks.push({ kind: 'rect', x: r.left, y: r.top, w: r.width, h: r.height, color: mine ? '#ff9100' : '#00e5ff', width: mine ? 3 : 1, dash: mine, label: el.id.slice(4) });
    // The "before / after" split of every card and the sticky band around it: a fifth of the card toward where the drag is now.
    if (list.mode !== 'masonry' && id !== undefined && !mine) {
      const size = list.rowsMode ? r.height : r.width;
      const mid = list.rowsMode ? r.top + r.height / 2 : r.left + r.width / 2;
      const shift = placed === id ? 0.2 * size : -0.2 * size;
      const [a, b] = [mid, mid + shift].sort((p, q) => p - q);
      if (list.rowsMode) marks.push({ kind: 'rect', x: r.left, y: a, w: r.width, h: Math.max(1, b - a), color: '#ff00e5', fill: 'rgba(255,0,229,0.28)' });
      else marks.push({ kind: 'rect', x: a, y: r.top, w: Math.max(1, b - a), h: r.height, color: '#ff00e5', fill: 'rgba(255,0,229,0.28)' });
      marks.push(list.rowsMode ? { kind: 'line', x1: r.left, y1: mid + shift, x2: r.right, y2: mid + shift, color: '#ffea00', width: 2 } : { kind: 'line', x1: mid + shift, y1: r.top, x2: mid + shift, y2: r.bottom, color: '#ffea00', width: 2 });
    }
  }
  if (list.mode === 'masonry' && list.viewRef?.dropBefore) {
    const entries = new Set<number>();
    for (let i = 0; i < list.count; i++) {
      const id = list.anyIdAt(i);
      if (id !== undefined && moving.has(id)) entries.add(i);
    }
    const trace: { x: number; y: number; w: number; h: number; before: number; score: number }[] = [];
    const hit = list.viewRef.dropBefore(point.x, point.y, entries, trace);
    for (const c of trace) {
      const chosen = hit?.before === c.before;
      marks.push({ kind: 'rect', x: c.x, y: c.y, w: c.w, h: c.h, color: chosen ? '#76ff03' : '#ffea00', width: chosen ? 4 : 1, dash: !chosen, fill: chosen ? 'rgba(118,255,3,0.18)' : undefined, label: chosen ? `before ${c.before} (${Math.round(c.score)}px)` : undefined });
    }
    if (hit) marks.push({ kind: 'text', x: point.x + 14, y: point.y + 24, text: `gain ${Math.round(hit.gain)}px (needs ${Math.round((list.sized.minColumn || 120) * 0.2)})`, color: '#76ff03' });
  }
  marks.push({ kind: 'line', x1: point.x - 14, y1: point.y, x2: point.x + 14, y2: point.y, color: '#ff1744', width: 2 });
  marks.push({ kind: 'line', x1: point.x, y1: point.y - 14, x2: point.x, y2: point.y + 14, color: '#ff1744', width: 2 });
  if (decidedPoint) marks.push({ kind: 'circle', x: decidedPoint.x, y: decidedPoint.y, r: 14, color: '#ffffff', width: 2 });
  marks.push({ kind: 'text', x: point.x + 14, y: point.y - 10, text: `placed before: ${placed === undefined ? '?' : (placed ?? 'end')}`, color: '#ffffff' });
  return marks;
}
