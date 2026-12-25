<script lang="ts">
  /**
   * Masonry ("trends board") view: columns of cards where each preview keeps
   * the real aspect ratio of its item. The whole layout is computed from the
   * item shapes (cheap numbers), and only cards near the viewport are in the
   * DOM, so 100k items scroll like 100.
   */
  import type { HTMLAttributes } from 'svelte/elements';
  import FolderCard from '../FolderCard.svelte';
  import ItemCard from '../ItemCard.svelte';
  import { LOOKS, type CardLook } from './look';
  import { itemOf, type NavKey, type ViewProps } from './types';

  const OVERSCAN = 600;
  /**
   * Cards keep each image's real shape. Only absurd ones are held back: a
   * strip 10 times wider than tall, or 8 times taller than wide.
   */
  const MIN_RATIO = 0.1;
  const MAX_RATIO = 8;

  let {
    count,
    shapes,
    entry,
    active,
    isSelected,
    onRange,
    onEntryClick,
    onOpen,
    onToggle,
    onMenu,
    onEntryContext,
    look = LOOKS.standard,
    scroller = $bindable(),
    ...rest
  }: ViewProps & {
    /** Height / width per entry: from the API for items, fixed for folders. */
    shapes: Float32Array;
    look?: CardLook;
    scroller?: HTMLDivElement;
  } & HTMLAttributes<HTMLDivElement> = $props();

  let width = $state(0);
  let viewport = $state(0);
  let scrollTop = $state(0);

  /**
   * How many entries at the start are folders. They are laid out as rows of their own and the items start below
   * them; otherwise the short folder cards would take the first columns and the items would crowd into the
   * empty ones beside them.
   */
  const lead = $derived.by(() => {
    let k = 0;
    while (k < count && entry(k).type === 'folder') k++;
    return k;
  });

  const layout = $derived.by(() => {
    const { pad, gap, minColumn, footer } = look;
    const inner = Math.max(0, width - pad * 2);
    const cols = Math.max(1, Math.floor((inner + gap) / (minColumn + gap)));
    const colWidth = (inner - gap * (cols - 1)) / cols;
    const n = Math.min(count, shapes.length);
    const tops = new Float64Array(n);
    const heights = new Float64Array(n);
    const column = new Uint16Array(n);
    const position = new Uint32Array(n);
    const columns: number[][] = Array.from({ length: cols }, () => []);
    const colHeight = new Array<number>(cols).fill(pad);
    for (let i = 0; i < n; i++) {
      // The items start below the leading folders, in every column.
      if (i === lead && lead > 0) colHeight.fill(Math.max(...colHeight));
      let c = 0;
      for (let k = 1; k < cols; k++) if (colHeight[k] < colHeight[c]) c = k;
      const ratio = Math.min(MAX_RATIO, Math.max(MIN_RATIO, shapes[i] || 1));
      const height = Math.round(colWidth * ratio) + footer;
      tops[i] = colHeight[c];
      heights[i] = height;
      column[i] = c;
      position[i] = columns[c].length;
      columns[c].push(i);
      colHeight[c] += height + gap;
    }
    return { cols, colWidth, tops, heights, column, position, columns, total: Math.max(...colHeight) };
  });

  const visible = $derived.by(() => {
    const { columns, tops, heights } = layout;
    const from = scrollTop - OVERSCAN;
    const to = scrollTop + viewport + OVERSCAN;
    const out: number[] = [];
    for (const list of columns) {
      // Binary search the first card in this column that ends below `from`.
      let lo = 0;
      let hi = list.length;
      while (lo < hi) {
        const mid = (lo + hi) >> 1;
        if (tops[list[mid]] + heights[list[mid]] < from) lo = mid + 1;
        else hi = mid;
      }
      for (let k = lo; k < list.length && tops[list[k]] <= to; k++) out.push(list[k]);
    }
    return out.sort((a, b) => a - b);
  });

  $effect(() => {
    if (visible.length > 0) onRange(visible[0], visible[visible.length - 1] + 1);
  });

  export function ensureVisible(index: number): void {
    if (!scroller || index >= layout.tops.length) return;
    const top = layout.tops[index] - look.gap;
    const bottom = layout.tops[index] + layout.heights[index] + look.gap;
    if (top < scroller.scrollTop) scroller.scrollTop = top;
    else if (bottom > scroller.scrollTop + viewport) scroller.scrollTop = bottom - viewport;
  }

  /**
   * Where to drop the cards being dragged so that, once the others have made
   * room, they land under the pointer. Masonry puts each card in the shortest
   * column, so the place follows from the order: this tries every place in the
   * order (one pass) and returns the entry the dragged cards should go before
   * (`count` for the end), with how much closer that is to the pointer than
   * where the dragged cards sit now (px).
   */
  export function dropBefore(x: number, y: number, moving: Set<number>,
    trace?: { x: number; y: number; w: number; h: number; before: number; score: number }[],
  ): { before: number; gain: number } | undefined {
    if (!scroller || moving.size === 0) return undefined;
    const { pad, gap, footer } = look;
    const { cols, colWidth, tops, heights, column } = layout;
    const box = scroller.getBoundingClientRect();
    const px = x - box.left + scroller.scrollLeft;
    const py = y - box.top + scroller.scrollTop;
    const n = tops.length;
    const own = Math.min(...moving);
    if (own >= n) return undefined;
    const height = (i: number) => Math.round(colWidth * Math.min(MAX_RATIO, Math.max(MIN_RATIO, shapes[i] || 1))) + footer;
    const mine = height(own);
    /** Distance from the pointer to a card at column `c`, top `top` (0 when it is over the card). */
    const away = (c: number, top: number, h: number) => {
      const left = pad + c * (colWidth + gap);
      const dx = Math.max(left - px, 0, px - (left + colWidth));
      const dy = Math.max(top - py, 0, py - (top + h));
      return Math.hypot(dx, dy);
    };
    const colHeight = new Array<number>(cols).fill(pad);
    let best = { before: n, score: Infinity };
    const consider = (before: number) => {
      let c = 0;
      for (let k = 1; k < cols; k++) if (colHeight[k] < colHeight[c]) c = k;
      // Over a card but not at its top: the nearer the middle of it the better, so a tie goes to the best fit.
      const score = away(c, colHeight[c], mine) + Math.abs(py - (colHeight[c] + mine / 2)) * 0.001;
      trace?.push({ x: box.left - scroller!.scrollLeft + pad + c * (colWidth + gap), y: box.top - scroller!.scrollTop + colHeight[c], w: colWidth, h: mine, before, score });
      if (score < best.score) best = { before, score };
    };
    for (let i = 0; i < n; i++) {
      if (i === lead && lead > 0) colHeight.fill(Math.max(...colHeight));
      if (moving.has(i)) continue;
      consider(i);
      let c = 0;
      for (let k = 1; k < cols; k++) if (colHeight[k] < colHeight[c]) c = k;
      colHeight[c] += height(i) + gap;
    }
    consider(count);
    const now = away(column[own], tops[own], heights[own]);
    return { before: best.before, gain: now - best.score };
  }

  /** Up and down stay in the same column, like reading a column of cards. */
  export function step(index: number, key: NavKey): number {
    const { column, position, columns } = layout;
    if (index >= column.length) return index;
    const list = columns[column[index]];
    const pos = position[index];
    const page = Math.max(1, Math.floor(viewport / (layout.colWidth + look.footer)));
    switch (key) {
      case 'ArrowRight':
        return index + 1;
      case 'ArrowLeft':
        return index - 1;
      case 'ArrowDown':
        return list[Math.min(list.length - 1, pos + 1)];
      case 'ArrowUp':
        return list[Math.max(0, pos - 1)];
      case 'PageDown':
        return list[Math.min(list.length - 1, pos + page)];
      case 'PageUp':
        return list[Math.max(0, pos - page)];
    }
  }
</script>

<div
  class="scroller"
  bind:this={scroller}
  bind:clientWidth={width}
  bind:clientHeight={viewport}
  onscroll={(e) => (scrollTop = e.currentTarget.scrollTop)}
  role="listbox"
  aria-multiselectable="true"
  {...rest}
>
  <div class="canvas" style:height={`${layout.total}px`}>
    {#each visible as index (index)}
      {const data = $derived(entry(index))}
      <div
        class="slot"
        style:transform={`translate(${look.pad + layout.column[index] * (layout.colWidth + look.gap)}px, ${layout.tops[index]}px)`}
        style:width={`${layout.colWidth}px`}
        style:height={`${layout.heights[index]}px`}
        role="presentation"
        onclick={(e) => onEntryClick(e, index)}
        ondblclick={() => onOpen(index)}
        oncontextmenu={(e) => onEntryContext(e, index)}
      >
        {#if data.type === 'folder'}
          <FolderCard folder={data.folder} {index} active={index === active} variant={look.variant} />
        {:else}
          <ItemCard
            item={itemOf(data)}
            {index}
            active={index === active}
            selected={isSelected(index)}
            onToggle={() => onToggle(index)}
            onMenu={(button) => onMenu(index, button)}
            variant={look.variant}
            footer={look.footer}
          />
        {/if}
      </div>
    {/each}
  </div>
</div>

<style>
  .scroller {
    position: relative;
    height: 100%;
    overflow-y: auto;
    /* Room for the scrollbar from the start: when it appeared later the
       columns, sized before it, overflowed sideways. */
    scrollbar-gutter: stable;
    contain: strict;
  }
  .canvas {
    position: relative;
  }
  :global([data-reordering]) .slot {
    transition: none;
  }
  .slot {
    position: absolute;
    top: 0;
    left: 0;
    /* When the width changes the columns stretch, and cards glide to their new places. */
    transition:
      transform var(--m-view) cubic-bezier(0.22, 1, 0.36, 1),
      width var(--m-view) cubic-bezier(0.22, 1, 0.36, 1),
      height var(--m-view) cubic-bezier(0.22, 1, 0.36, 1);
  }
</style>
