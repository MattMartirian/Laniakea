<script lang="ts">
  /** List and headlines views: one entry per row, virtualized. */
  import type { HTMLAttributes } from 'svelte/elements';
  import ItemRow from '../ItemRow.svelte';
  import VirtualList from '../VirtualList.svelte';
  import type { NavKey, ViewProps } from './types';

  let {
    compact = false,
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
    scroller = $bindable(),
    ...rest
  }: ViewProps & {
    compact?: boolean;
    scroller?: HTMLDivElement;
  } & HTMLAttributes<HTMLDivElement> = $props();

  let list = $state<VirtualList>();

  export function ensureVisible(index: number): void {
    list?.ensureVisible(index);
  }

  export function step(index: number, key: NavKey): number {
    const page = list?.pageSize() ?? 10;
    if (key === 'ArrowDown') return index + 1;
    if (key === 'ArrowUp') return index - 1;
    if (key === 'PageDown') return index + page;
    if (key === 'PageUp') return index - page;
    return index;
  }
</script>

<VirtualList
  bind:this={list}
  bind:scroller
  {count}
  rowHeight={compact ? 36 : 52}
  {onRange}
  role="grid"
  aria-rowcount={count}
  aria-multiselectable="true"
  {...rest}
>
  {#snippet row(index)}
    {const data = $derived(entry(index))}
    <!-- Mouse layer; the container's keyboard handler covers the same actions. -->
    <div
      class="hit"
      role="presentation"
      onclick={(e) => onEntryClick(e, index)}
      ondblclick={() => onOpen(index)}
      oncontextmenu={(e) => onEntryContext(e, index)}
    >
      <ItemRow
        {data}
        {index}
        {compact}
        active={index === active}
        selected={isSelected(index)}
        onToggle={() => onToggle(index)}
        onMenu={(button) => onMenu(index, button)}
      />
    </div>
  {/snippet}
</VirtualList>

<style>
  .hit {
    height: 100%;
  }
</style>
