<script lang="ts">
  /**
   * Main content controller: loads items page by page as they come into view
   * (GDD P2.1), keeps selection and keyboard behavior, and hands the drawing
   * to the chosen view (masonry, cards, list or headlines).
   */
  import { onDestroy, tick, untrack } from 'svelte';
  import EmptyState from './EmptyState.svelte';
  import FolderStrip from './FolderStrip.svelte';
  import { type RowData } from './ItemRow.svelte';
  import SelectionBar from './SelectionBar.svelte';
  import UnlockPanel from './UnlockPanel.svelte';
  import ViewBar from './ViewBar.svelte';
  import GridView from './views/GridView.svelte';
  import MasonryView from './views/MasonryView.svelte';
  import RowsView from './views/RowsView.svelte';
  import { LOOKS, type CardLook } from './views/look';
  import type { NavKey, ViewProps } from './views/types';
  import { api } from '../lib/api';
  import type { FolderNode, Item, ItemQuery } from '../lib/api/types';
  import type { MenuContext } from '../lib/menu-actions';
  import { deleteFolder, deleteItems, editItemTitle, errorText, moveInto } from '../lib/library-actions';
  import { motion } from '../lib/motion/index.svelte';
  import { toasts } from '../lib/state/toasts.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { contextMenu, wantsNativeMenu } from '../lib/state/contextmenu.svelte';
  import { library, ROOT_ID } from '../lib/state/library.svelte';
  import { selection } from '../lib/state/selection.svelte';
  import { listing } from '../lib/state/listing.svelte';
  import { view, type ViewMode } from '../lib/state/view.svelte';
  import { zoom } from '../lib/state/zoom.svelte';
  import { viewer } from '../lib/state/viewer.svelte';

  let {
    look = LOOKS.standard,
    mode: fixedMode,
    showSummary = true,
    showViewBar = true,
    showFolders = true,
    inlineFolders = false,
    framed = true,
    onOpenItem,
  }: {
    /** Card size and style for the masonry and cards views. */
    look?: CardLook;
    /** Forces one view and ignores the remembered choice. */
    mode?: ViewMode;
    /** Count, scope note and view bar above the items. */
    showSummary?: boolean;
    /** Sort and view switcher in the summary row (off when the header has them). */
    showViewBar?: boolean;
    /** Subfolder strip (grid views) or folder rows (list views). */
    showFolders?: boolean;
    /** Folders sit among the items in every view, where the folder's own choice puts them. */
    inlineFolders?: boolean;
    /** A box around the items; without it they sit on the page. */
    framed?: boolean;
    /** Opens an item, by its index among items; without it the shared viewer opens. */
    onOpenItem?: (index: number) => void;
  } = $props();

  const PAGE = 100;
  /** Height / width of a folder card in masonry: low, so items keep the room. */
  const FOLDER_SHAPE = 0.4;
  /** Narrowest card Ctrl + wheel can reach. */
  const MIN_CARD = 110;
  /** Wheel travel that counts as one step (a notch is 100). */
  const WHEEL_STEP = 50;
  const NAV_KEYS = new Set(['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'PageUp', 'PageDown']);

  let total = $state(0);
  let loaded = $state.raw<(Item | undefined)[]>([]);
  let shapes = $state.raw<Float32Array>(new Float32Array(0));
  let ready = $state(false);
  let active = $state(0);
  let scroller = $state<HTMLDivElement>();
  let viewRef = $state<{ ensureVisible(i: number): void; step(i: number, k: NavKey): number }>();
  let requested = new Set<number>();
  let generation = 0;

  /** The layout's look with the user's card size applied. */
  const sized = $derived({ ...look, minColumn: Math.round(look.minColumn * zoom.factor) });
  const mode = $derived(fixedMode ?? view.mode);
  const rowsMode = $derived(mode === 'list' || mode === 'headlines');
  const locked = $derived(library.current?.locked ?? false);
  const zone = $derived(library.current?.zone ?? 'public');
  /** Protected as soon as one selected item is, wherever it is listed. */
  const selectionZone = $derived(
    library.current
      ? zone
      : (loaded.find((i) => i && i.zone !== 'public' && selection.ids.has(i.id))?.zone ?? 'public'),
  );
  const folders = $derived(
    library.filtering || (inlineFolders ? view.folders === 'none' : !showFolders)
      ? []
      : library.current
        ? library.current.children
        : library.tree,
  );
  /**
   * "This folder is empty" is wrong for a folder whose items sit in
   * subfolders, even when this view does not list those subfolders.
   */
  const hasSubfolders = $derived(
    (library.current ? library.current.children : library.tree).length > 0,
  );
  /** Otherwise folders are entries only in the list views; grid views show them in a strip. */
  const folderEntries = $derived(inlineFolders || rowsMode ? folders.length : 0);
  const foldersLast = $derived(inlineFolders && view.folders === 'last');
  /** Index of the first folder and of the first item among the entries. */
  const folderStart = $derived(foldersLast ? total : 0);
  const offset = $derived(foldersLast ? 0 : folderEntries);
  // Folders at the end wait for the items, or they would jump down the page.
  const count = $derived(foldersLast && !ready ? 0 : folderEntries + total);
  const entryShapes = $derived.by(() => {
    if (folderEntries === 0) return shapes;
    // Until every item's shape is here, folders at the end have no place yet.
    if (foldersLast && shapes.length < total) return shapes;
    const all = new Float32Array(folderEntries + shapes.length);
    all.fill(FOLDER_SHAPE, folderStart, folderStart + folderEntries);
    all.set(shapes, offset);
    return all;
  });
  const query = $derived<ItemQuery>({
    folderId: library.currentId,
    text: library.text,
    tags: library.tags.map((f) => ({ ...f })),
    sort: view.sort,
    deep: view.subitems === 'on',
  });

  // Reload from scratch when the folder, filters, sort or lock state change.
  $effect(() => {
    const q = query;
    void library.version;
    if (locked) return;
    untrack(() => {
      const gen = ++generation;
      requested = new Set([0]);
      ready = false;
      loaded = [];
      shapes = new Float32Array(0);
      total = 0;
      active = 0;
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

  // Masonry needs every item's shape before it can place cards.
  $effect(() => {
    if (mode !== 'masonry' || !ready || locked) return;
    const gen = generation;
    const q = untrack(() => query);
    api.listShapes(q).then((s) => {
      if (gen === generation) shapes = s;
    });
  });

  /**
   * Ctrl + wheel: one column fewer (bigger cards) or more (smaller) per step,
   * so every step changes the size. The page itself never zooms.
   */
  function zoomBy(direction: 1 | -1): void {
    if (!scroller) return;
    const { gap, pad } = sized;
    const inner = Math.max(1, scroller.clientWidth - pad * 2);
    const cols = Math.max(1, Math.floor((inner + gap) / (sized.minColumn + gap)));
    const wanted = Math.max(1, cols - direction);
    // Just under an exact fit, so rounding never costs a column.
    const column = Math.max(MIN_CARD, (inner + gap) / wanted - gap - 1);
    // Already as small as it goes: stay put.
    if (direction === -1 && Math.floor((inner + gap) / (column + gap)) <= cols) return;
    zoom.set(column / look.minColumn);
  }

  $effect(() => {
    const el = scroller;
    if (!el) return;
    let travelled = 0;
    const onWheel = (event: WheelEvent) => {
      if (!event.ctrlKey) return;
      // Non-passive, so the webview's own page zoom can be stopped.
      event.preventDefault();
      if (rowsMode) return;
      travelled += event.deltaY;
      if (Math.abs(travelled) < WHEEL_STEP) return;
      zoomBy(travelled < 0 ? 1 : -1);
      travelled = 0;
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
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
    const first = Math.max(0, start - offset);
    const last = Math.min(total, end - offset) - 1;
    if (last < first) return;
    for (let p = Math.floor(first / PAGE); p <= Math.floor(last / PAGE); p++) loadPage(p);
  }

  function entry(index: number): RowData {
    const folder = index - folderStart;
    if (folder >= 0 && folder < folderEntries) return { type: 'folder', folder: folders[folder] };
    const item = loaded[index - offset];
    return item ? { type: 'item', item } : { type: 'loading' };
  }

  function itemAt(index: number): Item | undefined {
    const data = entry(index);
    return data.type === 'item' ? data.item : undefined;
  }

  function idAt(index: number): string | undefined {
    const data = entry(index);
    return data.type === 'item' ? data.item.id : undefined;
  }

  function open(index: number): void {
    const data = entry(index);
    if (data.type === 'folder') library.navigate(data.folder.id);
    else if (data.type === 'item' && onOpenItem) onOpenItem(index - offset);
    else if (data.type === 'item') viewer.index = index - offset;
  }

  function moveTo(index: number, extend: boolean): void {
    const next = Math.max(0, Math.min(count - 1, index));
    if (extend) {
      if (selection.anchor === null) selection.anchor = active;
      selection.extendTo(next, idAt);
    }
    active = next;
    viewRef?.ensureVisible(next);
  }

  async function selectAll(): Promise<void> {
    selection.replace(await api.listItemIds(query));
  }

  function toggle(index: number): void {
    const id = idAt(index);
    if (id) selection.toggle(id, index);
  }

  // --- shared listing state for layouts -----------------------------------

  $effect(() => {
    listing.total = total;
    listing.ready = ready;
  });

  $effect(() => {
    const data = entry(active);
    listing.focused = data.type === 'item' ? data.item : null;
    listing.focusedIndex = data.type === 'item' ? active - offset : -1;
  });

  listing.source = {
    get count() {
      return total;
    },
    at: (index) => loaded[index],
    load: (index) => loadPage(Math.floor(index / PAGE)),
  };

  onDestroy(() => {
    listing.source = null;
    listing.focused = null;
    listing.focusedIndex = -1;
  });

  // --- moving and ordering by dragging -------------------------------------

  const DRAG_START = 6;
  const EDGE = 48;
  /** Dragging may reorder only where the order is the user's own and the list is the folder's own. */
  const reorderable = $derived(
    view.sort === 'manual' &&
      !library.filtering &&
      view.subitems !== 'on' &&
      library.currentId !== ROOT_ID &&
      zone === 'public' &&
      !locked,
  );
  let dropLine = $state<{ x: number; y: number; w: number; h: number } | null>(null);

  /** The first item entry after `index` that is not being moved, as an id; null when none (the end). */
  function nextStayingId(index: number, moving: Set<string>): string | null | undefined {
    for (let i = index + 1; i < count; i++) {
      const data = entry(i);
      if (data.type === 'loading') return undefined;
      if (data.type === 'item' && !moving.has(data.item.id)) return data.item.id;
    }
    return null;
  }

  /** Where a drop at the pointer would put the items: before which item, and where to draw the line. */
  function reorderTarget(el: Element | null, x: number, y: number, moving: Set<string>) {
    const hit = el?.closest('[id^="row-"]');
    if (!hit || !scroller?.contains(hit)) return null;
    const index = Number(hit.id.slice(4));
    const data = entry(index);
    if (data.type !== 'item' || moving.has(data.item.id)) return null;
    const box = hit.getBoundingClientRect();
    const first = rowsMode ? y < box.top + box.height / 2 : x < box.left + box.width / 2;
    const before = first ? data.item.id : nextStayingId(index, moving);
    if (before === undefined) return null;
    const gap = rowsMode ? 0 : sized.gap / 2;
    const line = rowsMode
      ? { x: box.left, y: (first ? box.top : box.bottom) - 1, w: box.width, h: 2 }
      : { x: (first ? box.left - gap : box.right + gap) - 1, y: box.top, w: 2, h: box.height };
    return { before, line };
  }

  /** Items in their listed order, whichever order the selection was made in. */
  function inListOrder(ids: string[]): string[] {
    const wanted = new Set(ids);
    return loaded.flatMap((item) => (item && wanted.has(item.id) ? [item.id] : []));
  }

  /** Reorders in place, slides the cards to their new places, then tells the library. */
  async function reorder(ids: string[], before: string | null): Promise<void> {
    const moving = new Set(ids);
    const ordered = inListOrder(ids);
    const folderId = library.currentId;
    const known = ordered.length === moving.size && (before === null || loaded.some((i) => i?.id === before));
    const snapshot = new Map<string, DOMRect>();
    const visible = () => [...(scroller?.querySelectorAll<HTMLElement>('[id^="row-"]') ?? [])];
    for (const el of visible()) {
      const id = idAt(Number(el.id.slice(4)));
      if (id) snapshot.set(id, el.getBoundingClientRect());
    }
    if (known) {
      // The cards slide on their own below; the slots must not glide as well.
      if (scroller) scroller.dataset.reordering = '';
      // The same permutation for the items and their shapes, so masonry stays true.
      const slots = loaded.map((_, i) => i);
      const isMoving = (i: number) => !!loaded[i] && moving.has(loaded[i]!.id);
      const taken = slots.filter(isMoving);
      const rest = slots.filter((i) => !isMoving(i));
      const at = before === null ? rest.length : rest.findIndex((i) => loaded[i]?.id === before);
      rest.splice(at < 0 ? rest.length : at, 0, ...taken);
      if (shapes.length === loaded.length) shapes = Float32Array.from(rest, (i) => shapes[i]);
      loaded = rest.map((i) => loaded[i]);
      await tick();
      const duration = motion.duration('view');
      setTimeout(() => scroller && delete scroller.dataset.reordering, duration + 50);
      if (duration > 0) {
        for (const el of visible()) {
          const id = idAt(Number(el.id.slice(4)));
          const old = id ? snapshot.get(id) : undefined;
          if (!old) continue;
          const now = el.getBoundingClientRect();
          const dx = old.left - now.left;
          const dy = old.top - now.top;
          if (dx === 0 && dy === 0) continue;
          el.animate(
            [{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'none' }],
            { duration, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' },
          );
        }
      }
    }
    try {
      await api.reorderItems(folderId, ordered.length > 0 ? ordered : ids, before);
      if (!known) await library.refresh();
    } catch (err) {
      toasts.show(errorText(err));
      await library.refresh();
    }
  }

  /** Alt + arrows: one place earlier or later, the keyboard way of dragging. */
  function nudge(delta: -1 | 1): void {
    if (!reorderable) return;
    const ids = selection.size > 0 ? inListOrder([...selection.ids]) : inListOrder(idAt(active) ? [idAt(active)!] : []);
    if (ids.length === 0) return;
    const moving = new Set(ids);
    const places = ids.map((id) => loaded.findIndex((i) => i?.id === id) + offset);
    let before: string | null | undefined;
    if (delta === -1) {
      const prev = Math.min(...places) - 1;
      const data = entry(prev);
      if (data.type !== 'item') return;
      before = data.item.id;
    } else {
      before = nextStayingId(Math.max(...places) + 1, moving);
      if (before === undefined || Math.max(...places) + 1 >= count) return;
      if (entry(Math.max(...places) + 1).type !== 'item') return;
    }
    void reorder(ids, before);
    active = Math.max(0, Math.min(count - 1, active + delta));
    void tick().then(() => viewRef?.ensureVisible(active));
  }

  function startDrag(event: PointerEvent): void {
    if (event.button !== 0 || event.pointerType === 'touch') return;
    const source = (event.target as Element).closest('[id^="row-"]');
    if (!source || !scroller?.contains(source) || (event.target as Element).closest('button, input, a')) return;
    const sourceIndex = Number(source.id.slice(4));
    const sourceId = idAt(sourceIndex);
    if (!sourceId) return;
    const [startX, startY] = [event.clientX, event.clientY];
    let ghost: HTMLElement | null = null;
    let ids: string[] = [];
    let folderEl: Element | null = null;
    let target: { before: string | null; line: { x: number; y: number; w: number; h: number } } | null = null;
    let point = { x: startX, y: startY };
    let frame = 0;

    const place = () => {
      if (!ghost) return;
      ghost.style.transform = `translate(${point.x + 14}px, ${point.y + 14}px)`;
      const under = document.elementFromPoint(point.x, point.y);
      const next = under?.closest('[data-drop-folder]') ?? null;
      const folderId = next?.getAttribute('data-drop-folder');
      const usable = next && folderId !== library.currentId ? next : null;
      if (usable !== folderEl) {
        folderEl?.removeAttribute('data-drop-active');
        usable?.setAttribute('data-drop-active', '');
        folderEl = usable;
      }
      target = usable || !reorderable ? null : reorderTarget(under, point.x, point.y, new Set(ids));
      dropLine = target?.line ?? null;
    };
    const scrollLoop = () => {
      if (!ghost || !scroller) return;
      const box = scroller.getBoundingClientRect();
      if (point.y < box.top + EDGE) scroller.scrollTop -= 14;
      else if (point.y > box.bottom - EDGE) scroller.scrollTop += 14;
      place();
      frame = requestAnimationFrame(scrollLoop);
    };
    const move = (e: PointerEvent) => {
      point = { x: e.clientX, y: e.clientY };
      if (!ghost) {
        if (Math.hypot(point.x - startX, point.y - startY) < DRAG_START) return;
        ids = selection.ids.has(sourceId) ? inListOrder([...selection.ids]) : [sourceId];
        if (!selection.ids.has(sourceId)) selection.replace([sourceId]);
        ghost = document.createElement('div');
        ghost.className = 'drag-ghost';
        ghost.textContent = t('list.dragging', { count: ids.length });
        document.body.append(ghost);
        document.body.classList.add('dragging-items');
        scrollLoop();
      }
    };
    const end = (e: PointerEvent | null) => {
      cancelAnimationFrame(frame);
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', end);
      window.removeEventListener('keydown', key, true);
      if (!ghost) return;
      const folder = folderEl?.getAttribute('data-drop-folder');
      const drop = target;
      ghost.remove();
      folderEl?.removeAttribute('data-drop-active');
      document.body.classList.remove('dragging-items');
      dropLine = null;
      // The click that ends a drag must not select or open anything.
      const swallow = (c: Event) => c.stopPropagation();
      window.addEventListener('click', swallow, { capture: true, once: true });
      setTimeout(() => window.removeEventListener('click', swallow, true), 0);
      if (!e) return;
      if (folder) void moveInto(ids, folder);
      else if (drop) void reorder(ids, drop.before);
    };
    const key = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.stopPropagation();
      end(null);
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', end);
    window.addEventListener('keydown', key, true);
  }

  // --- context menus -------------------------------------------------------

  function folderContext(folder: FolderNode): MenuContext {
    const protectedOpen = folder.zone !== 'public' && !folder.locked;
    return {
      zone: folder.zone,
      folder,
      open: () => library.navigate(folder.id),
      lockZone: protectedOpen ? () => library.lockZone(folder.zone) : undefined,
    };
  }

  function itemContext(index: number): MenuContext {
    const id = idAt(index);
    const inSelection = id !== undefined && selection.ids.has(id);
    return {
      zone: inSelection ? selectionZone : (itemAt(index)?.zone ?? zone),
      count: inSelection ? selection.size : 1,
      itemIds: () => (inSelection ? [...selection.ids] : id ? [id] : []),
      itemName: !inSelection || selection.size === 1 ? itemAt(index)?.title : undefined,
      itemFile: itemAt(index)?.name,
      itemId: !inSelection || selection.size === 1 ? id : undefined,
      open: () => open(index),
      toggleSelect: () => toggle(index),
    };
  }

  /** Delete key: the selection, or else the focused item or folder. */
  /** F2: edit the title of the one selected item, or else the focused one. */
  function retitleFocused(): void {
    const target =
      selection.size === 1
        ? loaded.find((item) => item?.id === [...selection.ids][0])
        : (() => {
            const data = entry(active);
            return data.type === 'item' ? data.item : undefined;
          })();
    if (target && target.zone === 'public') editItemTitle(target.id, target.title, target.name);
  }

  function deleteFocused(): void {
    if (selection.size > 0) {
      const ids = [...selection.ids];
      const only = ids.length === 1 ? loaded.find((item) => item?.id === ids[0])?.title : undefined;
      deleteItems(ids, only);
      return;
    }
    const data = entry(active);
    if (data.type === 'item') deleteItems([data.item.id], data.item.title);
    else if (data.type === 'folder') deleteFolder(data.folder);
  }

  function backgroundContext(): MenuContext {
    return {
      zone,
      folder: library.current,
      viewId: library.currentId,
      selectAll: () => void selectAll(),
      refresh: () => void library.refresh(),
    };
  }

  function openEntryMenu(index: number, x: number, y: number): void {
    const data = entry(index);
    if (data.type === 'folder') contextMenu.open(x, y, 'folder', folderContext(data.folder));
    else if (data.type === 'item') contextMenu.open(x, y, 'item', itemContext(index));
  }

  function onEntryContext(event: MouseEvent, index: number): void {
    event.preventDefault();
    active = index;
    openEntryMenu(index, event.clientX, event.clientY);
  }

  function onMenu(index: number, anchor: HTMLElement): void {
    active = index;
    const rect = anchor.getBoundingClientRect();
    openEntryMenu(index, rect.left, rect.bottom + 4);
  }

  function openActiveMenu(): void {
    const el = document.getElementById(`row-${active}`);
    if (!el) return;
    const rect = el.getBoundingClientRect();
    openEntryMenu(active, rect.left + 24, rect.top + Math.min(rect.height, 48));
  }

  function onBackgroundContext(event: MouseEvent): void {
    if (event.defaultPrevented || wantsNativeMenu(event.target)) return;
    event.preventDefault();
    contextMenu.open(event.clientX, event.clientY, 'background', backgroundContext());
  }

  // --- keyboard and mouse --------------------------------------------------

  function onKeydown(event: KeyboardEvent): void {
    if (event.altKey && NAV_KEYS.has(event.key) && !['PageUp', 'PageDown'].includes(event.key)) {
      nudge(event.key === 'ArrowLeft' || event.key === 'ArrowUp' ? -1 : 1);
      event.preventDefault();
      return;
    }
    if (NAV_KEYS.has(event.key)) {
      moveTo(viewRef?.step(active, event.key as NavKey) ?? active, event.shiftKey);
      event.preventDefault();
      return;
    }
    switch (event.key) {
      case 'Home':
        moveTo(0, event.shiftKey);
        break;
      case 'End':
        moveTo(count - 1, event.shiftKey);
        break;
      case ' ':
        toggle(active);
        break;
      case 'Enter':
        open(active);
        break;
      case 'Escape':
        selection.clear();
        break;
      case 'Delete':
        deleteFocused();
        break;
      case 'F2':
        retitleFocused();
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

  function onEntryClick(event: MouseEvent, index: number): void {
    const id = idAt(index);
    const plain = !event.shiftKey && !event.ctrlKey && !event.metaKey;
    // A folder opens with one click, like in the sidebar.
    if (inlineFolders && plain && entry(index).type === 'folder') return open(index);
    if (id && event.shiftKey) {
      if (selection.anchor === null) selection.anchor = active;
      selection.extendTo(index, idAt);
    } else if (id && (event.ctrlKey || event.metaKey)) {
      selection.toggle(id, index);
    }
    active = index;
    scroller?.focus();
  }

  const common: ViewProps = $derived({
    count,
    entry,
    active,
    isSelected: (index: number) => {
      const id = idAt(index);
      return id !== undefined && selection.ids.has(id);
    },
    onRange,
    onEntryClick,
    onOpen: open,
    onToggle: toggle,
    onMenu,
    onEntryContext,
  });

  const containerAttrs = $derived({
    tabindex: 0,
    'aria-label': t('list.label'),
    'aria-describedby': 'grid-help',
    'aria-activedescendant': count > 0 ? `row-${active}` : undefined,
    onkeydown: onKeydown,
    onpointerdown: startDrag,
  });
</script>

{#if locked && library.current}
  <div class="middle"><UnlockPanel folder={library.current} /></div>
{:else}
  <div class="content" role="presentation" oncontextmenu={onBackgroundContext}>
    {#if showSummary}
      <div class="summary">
        <span role="status">
          {#if ready && (library.filtering || total > 0 || !hasSubfolders)}
            {library.filtering
              ? t('list.results', { count: total })
              : t('list.itemCount', { count: total })}
          {/if}
        </span>
        {#if library.filtering}
          <span class="scope">{t('list.scope')}</span>
        {/if}
        {#if showViewBar}<ViewBar />{/if}
      </div>
    {/if}

    <SelectionBar zone={selectionZone} />

    {#if !rowsMode && !inlineFolders}
      <FolderStrip
        {folders}
        onOpen={(f) => library.navigate(f.id)}
        onContext={(e, f) => {
          e.preventDefault();
          contextMenu.open(e.clientX, e.clientY, 'folder', folderContext(f));
        }}
      />
    {/if}

    {#if ready && count === 0 && (rowsMode || folders.length === 0)}
      <div class="middle">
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
        {:else if !library.current}
          <EmptyState icon="folder" title={t('empty.root')} body={t('empty.rootBody')} />
        {:else if !hasSubfolders}
          <EmptyState icon="folder" title={t('empty.folder')} body={t('empty.folderBody')} />
        {/if}
      </div>
    {:else if count > 0}
      <div class={['listbox', { framed }]}>
        {#if mode === 'masonry'}
          <MasonryView
            bind:this={viewRef}
            bind:scroller
            {...common}
            shapes={entryShapes}
            look={sized}
            {...containerAttrs}
          />
        {:else if mode === 'cards'}
          <GridView bind:this={viewRef} bind:scroller {...common} look={sized} {...containerAttrs} />
        {:else}
          <RowsView
            bind:this={viewRef}
            bind:scroller
            {...common}
            compact={mode === 'headlines'}
            {...containerAttrs}
          />
        {/if}
      </div>
    {/if}
  </div>
{/if}

{#if dropLine}
  <div
    class="drop-line"
    style:left={`${dropLine.x}px`}
    style:top={`${dropLine.y}px`}
    style:width={`${dropLine.w}px`}
    style:height={`${dropLine.h}px`}
  ></div>
{/if}

<p class="visually-hidden" id="grid-help">{t('list.help')}</p>

<style>
  .drop-line {
    position: fixed;
    z-index: 70;
    border-radius: 1px;
    background: var(--accent);
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--accent) 30%, transparent);
    pointer-events: none;
    transition: left var(--m-micro) ease-out, top var(--m-micro) ease-out;
  }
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
  .summary {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
    min-height: 32px;
    font-size: 13px;
    color: var(--text-2);
  }
  .scope {
    color: var(--text-3);
  }
  .listbox {
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }
  .framed {
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
  }
  .listbox :global([tabindex='0']:focus-visible) {
    outline: 2px solid var(--focus);
    outline-offset: -2px;
    border-radius: var(--radius-l);
  }
</style>
