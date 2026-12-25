<script lang="ts">
  /** Cards view: equal cards in as many columns as fit, virtualized by row. */
  import type { HTMLAttributes } from 'svelte/elements';
  import FolderCard from '../FolderCard.svelte';
  import ItemCard from '../ItemCard.svelte';
  import VirtualList from '../VirtualList.svelte';
  import { LOOKS, type CardLook } from './look';
  import { itemOf, type NavKey, type ViewProps } from './types';

  /** Preview area keeps a 16:10 frame in this view. */
  const PREVIEW_RATIO = 10 / 16;

  let {
    count,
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
    look?: CardLook;
    scroller?: HTMLDivElement;
  } & HTMLAttributes<HTMLDivElement> = $props();

  let width = $state(0);
  let list = $state<VirtualList>();

  const inner = $derived(Math.max(0, width - look.pad * 2));
  const cols = $derived(Math.max(1, Math.floor((inner + look.gap) / (look.minColumn + look.gap))));
  const cardWidth = $derived((inner - look.gap * (cols - 1)) / cols);
  const rowHeight = $derived(Math.round(cardWidth * PREVIEW_RATIO + look.footer + look.gap));
  const rows = $derived(Math.ceil(count / cols));

  export function ensureVisible(index: number): void {
    list?.ensureVisible(Math.floor(index / cols));
  }

  export function step(index: number, key: NavKey): number {
    const page = (list?.pageSize() ?? 3) * cols;
    switch (key) {
      case 'ArrowRight':
        return index + 1;
      case 'ArrowLeft':
        return index - 1;
      case 'ArrowDown':
        return index + cols;
      case 'ArrowUp':
        return index - cols;
      case 'PageDown':
        return index + page;
      case 'PageUp':
        return index - page;
    }
  }
</script>

<div class="frame" bind:clientWidth={width}>
  {#if width > 0}
    <VirtualList
      bind:this={list}
      bind:scroller
      count={rows}
      {rowHeight}
      onRange={(start, end) => onRange(start * cols, Math.min(count, end * cols))}
      role="listbox"
      aria-multiselectable="true"
      {...rest}
    >
      {#snippet row(r)}
        <div class="row" style:--cols={cols} style:--gap={`${look.gap}px`} style:--pad={`${look.pad}px`}>
          {#each { length: Math.min(cols, count - r * cols) } as _, c (c)}
            {const index = $derived(r * cols + c)}
            {const data = $derived(entry(index))}
            <div
              class="slot"
              style:height={`${rowHeight - look.gap}px`}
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
      {/snippet}
    </VirtualList>
  {/if}
</div>

<style>
  .frame {
    height: 100%;
  }
  .row {
    display: grid;
    grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
    gap: var(--gap);
    /* Each row starts with the gap, which also pads the top of the list. */
    padding: var(--gap) var(--pad) 0;
  }
</style>
