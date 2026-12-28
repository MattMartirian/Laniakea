<script lang="ts">
  /**
   * Main content controller: loads items page by page as they come into view
   * (GDD P2.1), keeps selection and keyboard behavior, and hands the drawing
   * to the chosen view (masonry, cards, list or headlines).
   */
  import { onDestroy } from 'svelte';
  import EmptyState from './EmptyState.svelte';
  import Galaxy from './Galaxy.svelte';
  import Pager from './Pager.svelte';
  import RootOrbit from './RootOrbit.svelte';
  import SelectionBar from './SelectionBar.svelte';
  import UnlockPanel from './UnlockPanel.svelte';
  import GridView from './views/GridView.svelte';
  import MasonryView from './views/MasonryView.svelte';
  import RowsView from './views/RowsView.svelte';
  import type { NavKey, ViewProps } from './views/types';
  import { api } from '../lib/api';
  import { t } from '../lib/i18n/index.svelte';
  import { listDrag } from '../lib/list/drag';
  import { followQuery } from '../lib/list/loading.svelte';
  import { listMenus } from '../lib/list/menus';
  import { ListModel, PAGE } from '../lib/list/model.svelte';
  import { listMotion } from '../lib/list/motion.svelte';
  import { listReorder } from '../lib/list/reorder';
  import { listSwipe } from '../lib/list/swipe';
  import { contextMenu } from '../lib/state/contextmenu.svelte';
  import { galaxy } from '../lib/state/galaxy.svelte';
  import { library } from '../lib/state/library.svelte';
  import { listing } from '../lib/state/listing.svelte';
  import { selection } from '../lib/state/selection.svelte';
  import { settings } from '../lib/state/settings.svelte';

  /** Wheel travel that counts as one step (a notch is 100). */
  const WHEEL_STEP = 50;
  const NAV_KEYS = new Set(['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'PageUp', 'PageDown']);

  const list = new ListModel();
  const moves = listMotion(list);
  followQuery(list, moves);
  const order = listReorder(list, moves);
  const swipe = listSwipe(list);
  const startDrag = listDrag(list, moves, order, swipe.startSwipe);
  const menus = listMenus(list);

  // What the viewer and the other panels read of the list.
  $effect(() => {
    listing.total = list.total;
    listing.ready = list.ready;
  });

  $effect(() => {
    const data = list.entry(list.active);
    listing.focused = data.type === 'item' ? data.item : null;
    listing.focusedIndex = data.type === 'item' ? list.itemIndex(list.active) : -1;
  });

  listing.source = {
    get count() {
      return list.total;
    },
    at: (index) => list.loaded[index],
    // While a new list is on its way a page of it would be dropped; whoever asked asks again when it arrives.
    load: (index) => {
      if (!list.reloading) list.loadPage(Math.floor(index / PAGE));
    },
    find: async (id) => (await api.listItemIds(list.query)).indexOf(id),
  };

  onDestroy(() => {
    listing.source = null;
    listing.focused = null;
    listing.focusedIndex = -1;
  });

  $effect(() => {
    const el = list.scroller;
    if (!el) return;
    let travelled = 0;
    const onWheel = (event: WheelEvent) => {
      if (!event.ctrlKey) return;
      // Non-passive, so the webview's own page zoom can be stopped.
      event.preventDefault();
      if (list.rowsMode) return;
      travelled += event.deltaY;
      if (Math.abs(travelled) < WHEEL_STEP) return;
      list.zoomBy(travelled < 0 ? 1 : -1);
      travelled = 0;
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  });

  // --- keyboard and mouse --------------------------------------------------

  function onKeydown(event: KeyboardEvent): void {
    if (event.altKey && NAV_KEYS.has(event.key) && !['PageUp', 'PageDown'].includes(event.key)) {
      order.nudge(event.key === 'ArrowLeft' || event.key === 'ArrowUp' ? -1 : 1);
      event.preventDefault();
      return;
    }
    if (NAV_KEYS.has(event.key)) {
      list.moveTo(list.viewRef?.step(list.active, event.key as NavKey) ?? list.active, event.shiftKey);
      event.preventDefault();
      return;
    }
    switch (event.key) {
      case 'Home':
        list.moveTo(0, event.shiftKey);
        break;
      case 'End':
        list.moveTo(list.count - 1, event.shiftKey);
        break;
      case ' ':
        list.toggle(list.active);
        break;
      case 'Enter':
        list.open(list.active);
        break;
      case 'Escape':
        selection.clear();
        break;
      case 'Delete':
        menus.deleteFocused();
        break;
      case 'F2':
        menus.retitleFocused();
        break;

      case 'a':
        if (!(event.ctrlKey || event.metaKey)) return;
        void menus.selectAll();
        break;
      case 'F10':
        if (!event.shiftKey) return;
        menus.openActiveMenu();
        break;
      case 'ContextMenu':
        menus.openActiveMenu();
        break;
      default:
        return;
    }
    event.preventDefault();
  }

  function onEntryClick(event: MouseEvent, index: number): void {
    if (swipe.state.swiped) return;
    const id = list.idAt(index);
    const plain = !event.shiftKey && !event.ctrlKey && !event.metaKey;
    // A folder opens with one click, like in the sidebar.
    if (plain && list.entry(index).type === 'folder') return list.open(index);
    if (id && event.shiftKey) {
      if (selection.anchor === null) selection.anchor = list.active;
      selection.extendTo(index, list.idAt);
    } else if (id && (event.ctrlKey || event.metaKey)) {
      selection.toggle(id, index);
    }
    list.active = index;
    list.scroller?.focus();
    // While something is selected, a plain click on a file picks or drops it: that is plainly what is wanted, and
    // opening the viewer in the middle of choosing would be a surprise.
    if (plain && id && selection.size > 0 && !(event.target as Element).closest('button, input, a')) {
      selection.toggle(id, index);
      return;
    }
    // A click on the file itself goes straight to its detail view (a setting), not on its buttons.
    const target = event.target as Element;
    if (plain && id && settings.openOnClick && !target.closest('button, input, a')) list.open(index);
  }

  const common: ViewProps = $derived({
    count: list.count,
    entry: list.entry,
    active: list.active,
    isSelected: (index: number) => {
      const id = list.idAt(index);
      return id !== undefined && selection.ids.has(id);
    },
    onRange: list.onRange,
    onEntryClick,
    onOpen: list.open,
    onToggle: list.toggle,
    onMenu: menus.onMenu,
    onEntryContext: menus.onEntryContext,
  });

  /** A plain click on empty space clears the selection and the highlighted card. */
  function onBackgroundClick(event: MouseEvent): void {
    if (event.button !== 0 || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const target = event.target as Element;
    if (target.closest('[id^="row-"], button, input, a, select, textarea')) return;
    if (selection.size > 0) selection.clear();
    // Nothing stays highlighted either; the arrow keys start again from the top.
    list.active = -1;
  }

  const containerAttrs = $derived({
    tabindex: 0,
    'aria-label': t('list.label'),
    'aria-describedby': 'grid-help',
    'aria-activedescendant': list.count > 0 && list.active >= 0 ? `row-${list.active}` : undefined,
    onkeydown: onKeydown,
    onpointerdown: startDrag,
    ondragstart: (e: DragEvent) => e.preventDefault(),
  });
</script>

{#if list.locked && library.current}
  <div class="middle"><UnlockPanel what={{ folder: library.current }} /></div>
{:else}
  <div class="content" role="presentation" oncontextmenu={menus.onBackgroundContext} onclick={onBackgroundClick}>
    <SelectionBar zone={list.selectionZone} onDelete={menus.deleteSelection} />

    {#if list.galaxyOn}
      <Galaxy demo={galaxy.demo} />
    {:else if list.orbit}
      <RootOrbit
        folders={list.folders}
        onOpen={(f) => library.navigate(f.id)}
        onContext={(e, f) => {
          e.preventDefault();
          contextMenu.open(e.clientX, e.clientY, 'folder', menus.folderContext(f));
        }}
      />
    {/if}

    {#if list.orbit || list.galaxyOn}
      <!-- The galaxy or the orbit screen above is the whole view. -->
    {:else if list.ready && list.count === 0 && (list.rowsMode || list.folders.length === 0)}
      <div class="middle">
        {#if library.filtering || settings.hiddenTypes.length > 0}
          <EmptyState icon="search" title={t('empty.noResults')} body={t('empty.noResultsBody')}>
            <button
              class="btn"
              type="button"
              onclick={() => {
                library.tags = [];
                library.text = '';
                settings.showAllTypes();
              }}
            >
              {t('empty.clearFilters')}
            </button>
          </EmptyState>
        {:else if !library.current}
          <EmptyState icon="folder" title={t('empty.root')} body={t('empty.rootBody')} />
        {:else if !list.hasSubfolders}
          <EmptyState icon="folder" title={t('empty.folder')} body={t('empty.folderBody')} />
        {/if}
      </div>
    {:else if list.count > 0}
      <div class="listbox" bind:this={list.listboxEl}>
        {#if list.mode === 'masonry'}
          <MasonryView
            bind:this={list.viewRef}
            bind:scroller={list.scroller}
            {...common}
            shapes={list.entryShapes}
            look={list.sized}
            {...containerAttrs}
          />
        {:else if list.mode === 'cards'}
          <GridView bind:this={list.viewRef} bind:scroller={list.scroller} {...common} look={list.sized} {...containerAttrs} />
        {:else}
          <RowsView
            bind:this={list.viewRef}
            bind:scroller={list.scroller}
            {...common}
            compact={list.mode === 'headlines'}
            {...containerAttrs}
          />
        {/if}
      </div>
      {#if list.paged}<Pager {list} />{/if}
    {/if}
  </div>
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
  /* Fills what is left of the area, so a message in it sits in the middle. */
  .middle {
    display: flex;
    flex: 1;
    min-height: 0;
    height: 100%;
    overflow: auto;
  }
  .content > .middle {
    height: auto;
  }
  .listbox {
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }
  /* The area takes the keyboard (arrows, Space, Enter) but is not itself outlined: the focus shows on the item. */
  .listbox :global([tabindex='0']:focus-visible) {
    outline: none;
  }
  /* Nothing in the file views is selected as text or picked up as a picture: only the app's own drag moves things. */
  .listbox {
    user-select: none;
    -webkit-user-select: none;
  }
  .listbox :global(input),
  .listbox :global(textarea) {
    user-select: text;
  }
</style>
