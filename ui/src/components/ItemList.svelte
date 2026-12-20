<script lang="ts">
  /**
   * Main content: subfolders first, then items, loaded page by page as they
   * scroll into view (GDD P2.1, "show first what arrives first").
   */
  import { untrack } from 'svelte';
  import EmptyState from './EmptyState.svelte';
  import ItemRow, { type RowData } from './ItemRow.svelte';
  import RowMenu from './RowMenu.svelte';
  import SelectionBar from './SelectionBar.svelte';
  import UnlockPanel from './UnlockPanel.svelte';
  import VirtualList from './VirtualList.svelte';
  import { api } from '../lib/api';
  import type { Item, ItemQuery } from '../lib/api/types';
  import { runAction, type ItemAction } from '../lib/actions';
  import { t } from '../lib/i18n/index.svelte';
  import { library } from '../lib/state/library.svelte';
  import { selection } from '../lib/state/selection.svelte';
  import { toasts } from '../lib/state/toasts.svelte';

  const PAGE = 100;
  const ROW_HEIGHT = 52;

  let total = $state(0);
  let loaded = $state.raw<(Item | undefined)[]>([]);
  let ready = $state(false);
  let active = $state(0);
  let menu = $state<{ index: number; x: number; y: number } | null>(null);
  let list = $state<VirtualList>();
  let scroller = $state<HTMLDivElement>();
  let requested = new Set<number>();
  let generation = 0;

  const locked = $derived(library.current?.locked ?? false);
  const zone = $derived(library.current?.zone ?? 'public');
  const folders = $derived(
    library.filtering ? [] : library.current ? library.current.children : library.tree,
  );
  const count = $derived(folders.length + total);
  const query = $derived<ItemQuery>({
    folderId: library.currentId,
    text: library.text,
    tags: library.tags.map((f) => ({ ...f })),
  });

  // Reload from scratch when the folder, the filters or the lock state change.
  $effect(() => {
    const q = query;
    void library.version;
    if (locked) return;
    untrack(() => {
      const gen = ++generation;
      requested = new Set([0]);
      ready = false;
      loaded = [];
      total = 0;
      active = 0;
      menu = null;
      selection.clear();
      scroller?.scrollTo(0, 0);
      api.listItems(q, 0, PAGE).then(
        (page) => {
          if (gen !== generation) return;
          const items: (Item | undefined)[] = new Array(page.total);
          page.items.forEach((item, i) => (items[i] = item));
          loaded = items;
          total = page.total;
          ready = true;
        },
        () => {
          if (gen === generation) ready = true;
        },
      );
    });
  });

  function loadPage(page: number): void {
    if (requested.has(page)) return;
    requested.add(page);
    const gen = generation;
    api.listItems(query, page * PAGE, PAGE).then((result) => {
      if (gen !== generation) return;
      const items = loaded.slice();
      result.items.forEach((item, i) => (items[page * PAGE + i] = item));
      loaded = items;
    });
  }

  function onRange(start: number, end: number): void {
    const first = Math.max(0, start - folders.length);
    const last = end - folders.length - 1;
    if (last < 0) return;
    for (let p = Math.floor(first / PAGE); p <= Math.floor(last / PAGE); p++) loadPage(p);
  }

  function rowData(index: number): RowData {
    if (index < folders.length) return { type: 'folder', folder: folders[index] };
    const item = loaded[index - folders.length];
    return item ? { type: 'item', item } : { type: 'loading' };
  }

  function idAt(index: number): string | undefined {
    const data = rowData(index);
    return data.type === 'item' ? data.item.id : undefined;
  }

  function open(index: number): void {
    const data = rowData(index);
    if (data.type === 'folder') library.navigate(data.folder.id);
    else if (data.type === 'item') toasts.show(t('viewer.notYet', { name: data.item.name }));
  }

  function moveTo(index: number, extend: boolean): void {
    const next = Math.max(0, Math.min(count - 1, index));
    if (extend) {
      if (selection.anchor === null) selection.anchor = active;
      selection.extendTo(next, idAt);
    }
    active = next;
    list?.ensureVisible(next);
  }

  function openMenu(index: number, anchor: HTMLElement): void {
    const rect = anchor.getBoundingClientRect();
    const x = Math.min(rect.right - 210, window.innerWidth - 220);
    const y = Math.min(rect.bottom + 4, window.innerHeight - 230);
    menu = { index, x: Math.max(8, x), y };
  }

  function closeMenu(): void {
    menu = null;
    scroller?.focus();
  }

  function pick(action: ItemAction): void {
    const index = menu?.index ?? active;
    closeMenu();
    if (action === 'open') open(index);
    else runAction(action, 1, zone);
  }

  async function selectAll(): Promise<void> {
    selection.replace(await api.listItemIds(query));
  }

  function onKeydown(event: KeyboardEvent): void {
    const page = list?.pageSize() ?? 10;
    const id = idAt(active);
    switch (event.key) {
      case 'ArrowDown':
        moveTo(active + 1, event.shiftKey);
        break;
      case 'ArrowUp':
        moveTo(active - 1, event.shiftKey);
        break;
      case 'PageDown':
        moveTo(active + page, event.shiftKey);
        break;
      case 'PageUp':
        moveTo(active - page, event.shiftKey);
        break;
      case 'Home':
        moveTo(0, event.shiftKey);
        break;
      case 'End':
        moveTo(count - 1, event.shiftKey);
        break;
      case ' ':
        if (id) selection.toggle(id, active);
        break;
      case 'Enter':
        open(active);
        break;
      case 'Escape':
        selection.clear();
        break;
      case 'a':
        if (!(event.ctrlKey || event.metaKey)) return;
        void selectAll();
        break;
      case 'F10':
        if (!event.shiftKey) return;
        openActiveMenu();
        break;
      case 'ContextMenu':
        openActiveMenu();
        break;
      default:
        return;
    }
    event.preventDefault();
  }

  function openActiveMenu(): void {
    const row = document.getElementById(`row-${active}`);
    if (row && idAt(active)) openMenu(active, row.querySelector('.actions button') ?? row);
  }

  function onRowClick(event: MouseEvent, index: number): void {
    const id = idAt(index);
    if (id && event.shiftKey) {
      if (selection.anchor === null) selection.anchor = active;
      selection.extendTo(index, idAt);
    } else if (id && (event.ctrlKey || event.metaKey)) {
      selection.toggle(id, index);
    }
    active = index;
    scroller?.focus();
  }
</script>

{#if locked && library.current}
  <UnlockPanel folder={library.current} />
{:else}
  <div class="content">
    <div class="summary">
      <span role="status">
        {#if ready && (library.filtering || total > 0 || folders.length === 0)}
          {library.filtering
            ? t('list.results', { count: total })
            : t('list.itemCount', { count: total })}
        {/if}
      </span>
      {#if library.filtering}
        <span class="scope">{t('list.scope')}</span>
      {/if}
    </div>

    <SelectionBar {zone} />

    {#if ready && count === 0}
      {#if library.filtering}
        <EmptyState icon="search" title={t('empty.noResults')} body={t('empty.noResultsBody')}>
          <button
            class="btn"
            type="button"
            onclick={() => {
              library.tags = [];
              library.text = '';
            }}
          >
            {t('empty.clearFilters')}
          </button>
        </EmptyState>
      {:else}
        <EmptyState icon="folder" title={t('empty.folder')} body={t('empty.folderBody')} />
      {/if}
    {:else}
      <div class="listbox">
        <VirtualList
          bind:this={list}
          bind:scroller
          {count}
          rowHeight={ROW_HEIGHT}
          {onRange}
          role="grid"
          tabindex={0}
          aria-label={t('list.label')}
          aria-describedby="grid-help"
          aria-rowcount={count}
          aria-multiselectable="true"
          aria-activedescendant={count > 0 ? `row-${active}` : undefined}
          onkeydown={onKeydown}
        >
          {#snippet row(index)}
            {const data = $derived(rowData(index))}
            <!-- Mouse layer; the grid's keyboard handler covers the same actions. -->
            <div
              class="hit"
              role="presentation"
              onclick={(e) => onRowClick(e, index)}
              ondblclick={() => open(index)}
            >
              <ItemRow
                {data}
                {index}
                active={index === active}
                selected={data.type === 'item' && selection.ids.has(data.item.id)}
                onToggle={() => data.type === 'item' && selection.toggle(data.item.id, index)}
                onMenu={(button) => {
                  active = index;
                  openMenu(index, button);
                }}
              />
            </div>
          {/snippet}
        </VirtualList>
      </div>
    {/if}
  </div>
{/if}

{#if menu}
  <RowMenu x={menu.x} y={menu.y} {zone} onPick={pick} onClose={closeMenu} />
{/if}

<p class="visually-hidden" id="grid-help">{t('list.help')}</p>

<style>
  .content {
    display: flex;
    flex-direction: column;
    gap: 10px;
    height: 100%;
    min-height: 0;
  }
  .summary {
    display: flex;
    gap: 8px;
    align-items: baseline;
    min-height: 20px;
    font-size: 13px;
    color: var(--text-2);
  }
  .scope {
    color: var(--text-3);
  }
  .listbox {
    flex: 1;
    min-height: 0;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
    overflow: hidden;
  }
  .listbox :global([role='grid']:focus-visible) {
    outline: 2px solid var(--focus);
    outline-offset: -2px;
    border-radius: var(--radius-l);
  }
  .hit {
    height: 100%;
  }
</style>
