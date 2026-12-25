<script lang="ts">
  /**
   * Fixed-height virtualized list (GDD P2.2): only the visible rows plus a
   * small margin exist in the DOM, so 100k rows cost about the same as 100.
   */
  import type { Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';

  let {
    count,
    rowHeight,
    overscan = 6,
    row,
    onRange,
    scroller = $bindable(),
    ...rest
  }: {
    count: number;
    rowHeight: number;
    overscan?: number;
    row: Snippet<[number]>;
    onRange?: (start: number, end: number) => void;
    scroller?: HTMLDivElement;
  } & HTMLAttributes<HTMLDivElement> = $props();

  let scrollTop = $state(0);
  let viewport = $state(0);

  const start = $derived(Math.max(0, Math.floor(scrollTop / rowHeight) - overscan));
  const end = $derived(Math.min(count, Math.ceil((scrollTop + viewport) / rowHeight) + overscan));
  const indices = $derived(Array.from({ length: Math.max(0, end - start) }, (_, i) => start + i));

  $effect(() => {
    onRange?.(start, end);
  });

  /** What stays showing past a row's edge, so the outline of the focused card is not cut by the scroll area. */
  const EDGE = 4;

  /** Scrolls the minimum needed to make a row fully visible, with its outline. */
  export function ensureVisible(index: number): void {
    if (!scroller) return;
    const top = index * rowHeight;
    if (top - EDGE < scroller.scrollTop) scroller.scrollTop = Math.max(0, top - EDGE);
    else if (top + rowHeight + EDGE > scroller.scrollTop + viewport) {
      scroller.scrollTop = top + rowHeight + EDGE - viewport;
    }
  }

  /** Rows that fit in the viewport, for PageUp and PageDown. */
  export function pageSize(): number {
    return Math.max(1, Math.floor(viewport / rowHeight) - 1);
  }
</script>

<div
  class="scroller"
  bind:this={scroller}
  bind:clientHeight={viewport}
  onscroll={(e) => (scrollTop = e.currentTarget.scrollTop)}
  {...rest}
>
  <div class="spacer" style:height={`${count * rowHeight}px`}>
    {#each indices as index (index)}
      <div class="slot" style:transform={`translateY(${index * rowHeight}px)`} style:height={`${rowHeight}px`}>
        {@render row(index)}
      </div>
    {/each}
  </div>
</div>

<style>
  .scroller {
    position: relative;
    height: 100%;
    overflow-y: auto;
    contain: strict;
  }
  .spacer {
    position: relative;
  }
  .slot {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
  }
</style>
