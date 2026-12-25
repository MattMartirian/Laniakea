<script lang="ts">
  /**
   * Main content controller: loads items page by page as they come into view
   * (GDD P2.1), keeps selection and keyboard behavior, and hands the drawing
   * to the chosen view (masonry, cards, list or headlines).
   */
  import { onDestroy, tick, untrack } from 'svelte';
  import EmptyState from './EmptyState.svelte';
  import FolderStrip from './FolderStrip.svelte';
  import Galaxy from './Galaxy.svelte';
  import RootOrbit from './RootOrbit.svelte';
  import { type RowData } from './ItemRow.svelte';
  import SelectionBar from './SelectionBar.svelte';
  import Icon from './Icon.svelte';
  import UnlockPanel from './UnlockPanel.svelte';
  import ViewBar from './ViewBar.svelte';
  import GridView from './views/GridView.svelte';
  import MasonryView from './views/MasonryView.svelte';
  import RowsView from './views/RowsView.svelte';
  import { LOOKS, type CardLook } from './views/look';
  import type { NavKey, ViewProps } from './views/types';
  import { api } from '../lib/api';
  import type { FolderNode, FolderSlot, Item, ItemQuery } from '../lib/api/types';
  import type { MenuContext, SelectionTarget, SelectionTools } from '../lib/menu-actions';
  import { deleteFolder, deleteItems, editItemTitle, errorText, moveInto } from '../lib/library-actions';
  import { motion } from '../lib/motion/index.svelte';
  import { toasts } from '../lib/state/toasts.svelte';
  import { thumbLog } from '../lib/state/thumblog.svelte';
  import { clearMarks, dragDebug, drawMarks, listenForDragDebug, type Mark } from '../lib/devtools/drag-debug';
  import { DEVTOOLS } from '../lib/devtools';
  import { t } from '../lib/i18n/index.svelte';
  import { contextMenu, wantsNativeMenu } from '../lib/state/contextmenu.svelte';
  import { galaxy } from '../lib/state/galaxy.svelte';
  import { library, ROOT_ID } from '../lib/state/library.svelte';
  import { selection } from '../lib/state/selection.svelte';
  import { settings } from '../lib/state/settings.svelte';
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
  /** Height / width of a folder card in masonry: the preview of a card in the cards view, so a folder is as big as a file. */
  const FOLDER_SHAPE = 10 / 16;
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
  let viewRef = $state<{
    ensureVisible(i: number): void;
    step(i: number, k: NavKey): number;
    dropBefore?(
      x: number,
      y: number,
      moving: Set<number>,
      trace?: { x: number; y: number; w: number; h: number; before: number; score: number }[],
    ): { before: number; gain: number } | undefined;
  }>();
  let requested = new Set<number>();
  let generation = 0;

  /** The layout's look with the user's card size applied. */
  const sized = $derived({ ...look, minColumn: Math.round(look.minColumn * zoom.factor) });
  const mode = $derived(fixedMode ?? view.mode);
  const rowsMode = $derived(mode === 'list' || mode === 'headlines');
  // Another view is a different set of cards, so there is nothing to glide: the whole area arrives, fading in and
  // rising a little (a fade alone when movement is off; nothing at "none").
  let listboxEl = $state<HTMLElement>();
  let shownMode = untrack(() => mode);
  $effect(() => {
    const now = mode;
    if (now === shownMode) return;
    shownMode = now;
    void tick().then(() => {
      const duration = motion.duration('view');
      if (!listboxEl || duration <= 0) return;
      const from = motion.allowsMovement ? { opacity: 0, transform: 'translateY(10px)' } : { opacity: 0 };
      listboxEl.animate([from, { opacity: 1, transform: 'none' }], { duration, easing: EASE });
    });
  });
  const locked = $derived(library.current?.locked ?? false);
  const zone = $derived(library.current?.zone ?? 'public');
  /** Protected as soon as one selected item is, wherever it is listed. */
  const selectionZone = $derived(
    library.current
      ? zone
      : (loaded.find((i) => i && i.zone !== 'public' && selection.ids.has(i.id))?.zone ?? 'public'),
  );
  const childFolders = $derived(
    library.filtering || (inlineFolders ? view.folders === 'none' : !showFolders)
      ? []
      : library.current
        ? library.current.children
        : library.tree,
  );
  /** Folders the user placed by hand among the items: only in the manual order. */
  /** While a folder is being dragged, the folders are laid out among the items even before the view says so. */
  let forceAmong = $state(false);
  const among = $derived(
    (inlineFolders || rowsMode) && view.ordering === 'manual' && (view.folders === 'among' || forceAmong) && !!library.current,
  );
  /** Where each subfolder sits among the items, in sequence order; only read in `among`. */
  let slots = $state.raw<FolderSlot[]>([]);
  const folders = $derived.by(() => {
    if (!among) return childFolders;
    const byId = new Map(childFolders.map((f) => [f.id, f]));
    const placed = slots.flatMap((s) => (byId.has(s.id) ? [byId.get(s.id)!] : []));
    const seen = new Set(placed.map((f) => f.id));
    return [...placed, ...childFolders.filter((f) => !seen.has(f.id))];
  });
  /**
   * "This folder is empty" is wrong for a folder whose items sit in
   * subfolders, even when this view does not list those subfolders.
   */
  const hasSubfolders = $derived(
    (library.current ? library.current.children : library.tree).length > 0,
  );
  /** Otherwise folders are entries only in the list views; grid views show them in a strip. */
  const folderEntries = $derived(inlineFolders || rowsMode ? folders.length : 0);
  const foldersLast = $derived(inlineFolders && view.folders === 'last' && !among);
  /** The galaxy view, or the example galaxy, takes the place of the list. */
  const galaxyOn = $derived(mode === 'galaxy' || (DEVTOOLS && galaxy.demo));
  /** The root with only its folders showing gets a screen of its own in the card views. */
  const atBareRoot = $derived(!library.current && !library.filtering && !rowsMode && folders.length > 0 && settings.rootOrbit);
  const orbit = $derived(atBareRoot && ready && total === 0);
  /** Until the list says whether the root has files of its own, neither layout is drawn: one frame of the grid before the orbit looked wrong. */
  const rootPending = $derived(atBareRoot && !ready);
  /** Index of the first folder and of the first item among the entries. */
  /** For each folder, how many items come before it: 0 at the start, all of them at the end. */
  const folderSlot = $derived.by(() => {
    if (folderEntries === 0) return [] as number[];
    if (!among) return folders.map(() => (foldersLast ? total : 0));
    const placed = new Map(slots.map((s) => [s.id, s.slot]));
    let floor = 0;
    return folders.map((f) => (floor = Math.min(total, Math.max(floor, placed.get(f.id) ?? 0))));
  });
  /** Entry index of every folder, ascending. */
  const folderPos = $derived(folderSlot.map((slot, k) => slot + k));
  // Folders at the end or among the items wait for them, or they would jump down the page.
  const waitsForItems = $derived(foldersLast || among);
  /** Every entry of the list, folders and items, however many pages it is cut into. */
  const allEntries = $derived((waitsForItems && !ready) || rootPending ? 0 : folderEntries + total);
  // Pages: the view shows `count` entries, starting at entry `base` of the whole list. Everything below that takes an
  // index (the cards, the keys, the selection) works inside the page; only these few functions reach past it.
  const pageSize = $derived(settings.pageSizeFor(mode));
  const paged = $derived(pageSize > 0 && allEntries > pageSize);
  const pages = $derived(paged ? Math.ceil(allEntries / pageSize) : 1);
  let pageNo = $state(0);
  /** The query the current page belongs to. */
  let pageKey = '';
  /** Another view or another page size is another list of pages: back to the first. */
  $effect(() => {
    void mode;
    void pageSize;
    untrack(() => (pageNo = 0));
  });

  async function goToPage(next: number): Promise<void> {
    const to = Math.max(0, Math.min(pages - 1, Math.round(next)));
    if (to === page) return;
    pageNo = to;
    active = 0;
    selection.clear();
    await tick();
    scroller?.scrollTo(0, 0);
  }
  const page = $derived(Math.min(pageNo, pages - 1));
  const base = $derived(paged ? page * pageSize : 0);
  const count = $derived(paged ? Math.min(pageSize, allEntries - base) : allEntries);
  /** How many of the ascending numbers are below `limit` (or at most it, with `inclusive`). */
  function below(sorted: number[], limit: number, inclusive = false): number {
    let lo = 0;
    let hi = sorted.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (sorted[mid] < limit || (inclusive && sorted[mid] === limit)) lo = mid + 1;
      else hi = mid;
    }
    return lo;
  }
  /** Index among the items of the entry at `index`. */
  const itemIndex = (index: number): number => index + base - below(folderPos, index + base);
  /** Entry index of the item at `item`. */
  const entryOfItem = (item: number): number => item + below(folderSlot, item, true) - base;
  const allShapes = $derived.by(() => {
    if (folderEntries === 0) return shapes;
    // Until every item's shape is here, folders after some items have no place yet.
    if (waitsForItems && shapes.length < total) return shapes;
    const all = new Float32Array(folderEntries + shapes.length);
    let from = 0;
    let to = 0;
    folderPos.forEach((pos) => {
      all.set(shapes.subarray(from, from + pos - to), to);
      from += pos - to;
      to = pos;
      all[to++] = FOLDER_SHAPE;
    });
    all.set(shapes.subarray(from), to);
    return all;
  });
  const entryShapes = $derived(paged ? allShapes.subarray(base, base + count) : allShapes);
  const query = $derived<ItemQuery>({
    folderId: library.currentId,
    text: library.text,
    ...library.queryTags(),
    sort: view.ordering,
    seed: view.shuffleSeed ?? 0,
    hiddenKinds: settings.hiddenTypes,
    deep: view.subitems === 'on',
  });

  // Reload from scratch when the folder, filters, sort or lock state change.
  $effect(() => {
    const q = query;
    void library.version;
    if (locked) return;
    untrack(() => {
      const gen = ++generation;
      // Where the cards were, so the ones that stay glide to their new place instead of jumping (a search, a sort).
      // A different folder has nothing to glide from: its cards arrive one after another.
      const sameFolder = ready && arrivedIn === q.folderId;
      thumbLog.add('RELOAD', { gen, sameFolder, folder: q.folderId.slice(0, 8), text: q.text.length, tags: q.tags.length, sort: q.sort, hidden: q.hiddenKinds?.length ?? 0 });
      arrival = { before: sameFolder && motion.duration('view') > 0 ? snapshot() : null };
      arrivedIn = q.folderId;
      requested = new Set([0]);
      reloading = true;
      // In the same folder the cards on screen stay where they are until the new list arrives, so they are not torn
      // down and rebuilt (which would reload their thumbnails); another folder starts from an empty list.
      if (!sameFolder) {
        ready = false;
        loaded = [];
        shapes = new Float32Array(0);
        total = 0;
      }
      active = 0;
      selection.clear();
      scroller?.scrollTo(0, 0);
      // A tag edit reloads the same list: the page stays. A new folder, search or order starts at the first one.
      const key = JSON.stringify(q);
      if (key !== pageKey) pageNo = 0;
      pageKey = key;
      // Masonry needs the shapes of the new list too; in the same folder they come together with it.
      const withShapes = sameFolder && mode === 'masonry';
      Promise.all([api.listItems(q, 0, PAGE), withShapes ? api.listShapes(q) : Promise.resolve(null)]).then(
        ([page, newShapes]) => {
          if (gen !== generation) return;
          const items: (Item | undefined)[] = new Array(page.total);
          page.items.forEach((item, i) => (items[i] = item));
          thumbLog.add('arrived', { gen, total: page.total, first: page.items.slice(0, 4).map((i) => i.id.slice(0, 6)) });
          loaded = items;
          total = page.total;
          if (newShapes) shapes = newShapes;
          ready = true;
          reloading = false;
          // The window kept moving while the list was on its way: ask for the pages it shows now.
          onRange(seen.start, seen.end);
          if (mode !== 'masonry' || newShapes) void playArrival();
        },
        () => {
          if (gen !== generation) return;
          ready = true;
          reloading = false;
        },
      );
    });
  });

  // Where the subfolders sit among the items, for a view whose folders the user placed by hand.
  $effect(() => {
    const viewId = library.currentId;
    void library.version;
    const deep = view.subitems === 'on';
    if (!among || locked || library.current === undefined || library.filtering) return;
    api.folderSlots(viewId, deep).then(
      (s) => viewId === untrack(() => library.currentId) && (slots = s),
      () => (slots = []),
    );
  });

  // Masonry needs every item's shape before it can place cards.
  $effect(() => {
    if (mode !== 'masonry' || !ready || locked) return;
    const gen = generation;
    const q = untrack(() => query);
    api.listShapes(q).then((s) => {
      if (gen !== generation) return;
      shapes = s;
      void playArrival();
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

  /** The rows on screen, and whether a new list is still on its way (pages asked for now would land in the old one). */
  let seen = { start: 0, end: 0 };
  let reloading = false;

  function onRange(start: number, end: number): void {
    seen = { start, end };
    if (reloading) return;
    const first = Math.max(0, itemIndex(start));
    const last = Math.min(total, itemIndex(end)) - 1;
    if (last < first) return;
    for (let p = Math.floor(first / PAGE); p <= Math.floor(last / PAGE); p++) loadPage(p);
  }

  function entry(position: number): RowData {
    const index = position + base;
    const folder = below(folderPos, index);
    if (folderPos[folder] === index) return { type: 'folder', folder: folders[folder] };
    const item = loaded[index - folder];
    return item ? { type: 'item', item } : { type: 'loading' };
  }

  /** Id of an item or, where folders can be placed by hand, of a folder; undefined while loading. */
  function anyIdAt(index: number): string | undefined {
    const data = entry(index);
    if (data.type === 'item') return data.item.id;
    return data.type === 'folder' ? data.folder.id : undefined;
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
    else if (data.type === 'item' && onOpenItem) onOpenItem(itemIndex(index));
    else if (data.type === 'item') viewer.index = itemIndex(index);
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

  /**
   * The ways to pick items in bulk, for the selection menu. They work on ids from the service, so the folder
   * and the page count in full without every item having to be loaded or drawn.
   */
  async function selectionTools(subject?: number): Promise<SelectionTools> {
    const all = await api.listItemIds(query);
    const group = (ids: string[]): SelectionTarget => {
      const on = ids.length > 0 && ids.every((id) => selection.ids.has(id));
      return { on, run: () => selection.setMany(ids, !on) };
    };
    const slice = (from: number, to: number): string[] => all.slice(Math.max(0, from), Math.max(0, to));
    const id = subject === undefined ? undefined : idAt(subject);
    return {
      subject: id === undefined || subject === undefined ? undefined : { on: selection.ids.has(id), run: () => toggle(subject) },
      visible: group(slice(itemIndex(seen.start), itemIndex(seen.end))),
      page: group(slice(itemIndex(0), itemIndex(count))),
      folder: group(all),
    };
  }

  // A drag with Ctrl held picks (or, from a picked item, drops) every item the pointer passes over.
  /** The click that follows a swipe must not toggle the item the swipe ended on. */
  let swiped = false;

  function startSwipe(event: PointerEvent, source: HTMLElement): void {
    const first = idAt(Number(source.id.slice(4)));
    if (!first) return;
    const on = !selection.ids.has(first);
    const seenIds = new Set<string>();
    const apply = (element: Element | null): void => {
      const row = element?.closest<HTMLElement>('[id^="row-"]');
      if (!row || !scroller?.contains(row)) return;
      const index = Number(row.id.slice(4));
      const id = idAt(index);
      if (!id || seenIds.has(id)) return;
      seenIds.add(id);
      selection.setMany([id], on);
      selection.anchor = index;
      active = index;
    };
    apply(source);
    const move = (e: PointerEvent): void => {
      if (e.pointerId !== event.pointerId) return;
      if (Math.hypot(e.clientX - event.clientX, e.clientY - event.clientY) > 3) swiped = true;
      apply(document.elementFromPoint(e.clientX, e.clientY));
    };
    const noText = (e: Event): void => e.preventDefault();
    const end = (): void => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', end);
      window.removeEventListener('pointercancel', end);
      document.removeEventListener('selectstart', noText);
      // A click arrives right after the release; a plain Ctrl+click without a swipe is left to it.
      setTimeout(() => (swiped = false), 0);
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', end);
    window.addEventListener('pointercancel', end);
    document.addEventListener('selectstart', noText);
    event.preventDefault();
  }

  // --- shared listing state for layouts -----------------------------------

  $effect(() => {
    listing.total = total;
    listing.ready = ready;
  });

  $effect(() => {
    const data = entry(active);
    listing.focused = data.type === 'item' ? data.item : null;
    listing.focusedIndex = data.type === 'item' ? itemIndex(active) : -1;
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
  const EASE = 'cubic-bezier(0.22, 1, 0.36, 1)';
  /** Dragging may reorder where the order is the user's own: every view, root and filtered ones included, keeps its own. */
  const reorderable = $derived(view.ordering === 'manual' && zone === 'public' && !locked);

  /** The first item entry after `index` that is not being moved, as an id; null when none (the end). */
  function nextStayingId(index: number, moving: Set<string>): string | null | undefined {
    for (let i = index + 1; i < count; i++) {
      const data = entry(i);
      if (data.type === 'loading') return undefined;
      if (data.type === 'item' && !moving.has(data.item.id)) return data.item.id;
      if (data.type === 'folder' && among && !moving.has(data.folder.id)) return data.folder.id;
    }
    return null;
  }

  /** Before which item a drop at the pointer would place the moving ones; undefined when not over a card. */
  function reorderTarget(
    el: Element | null,
    x: number,
    y: number,
    moving: Set<string>,
    current?: string | null,
  ): string | null | undefined {
    if (mode === 'masonry' && viewRef?.dropBefore) return masonryTarget(x, y, moving, current);
    const hit = el?.closest('[id^="row-"]');
    if (!hit || !scroller?.contains(hit)) return undefined;
    const index = Number(hit.id.slice(4));
    const data = entry(index);
    const id = anyIdAt(index);
    if (id === undefined || (data.type === 'folder' && !among) || moving.has(id)) return undefined;
    const box = hit.getBoundingClientRect();
    // Sticky: the split between "before" and "after" this card moves a fifth of the card toward the side it is on now, so
    // the card does not flip sides each time the others make room and slide under the pointer.
    const size = rowsMode ? box.height : box.width;
    const mid = (rowsMode ? box.top + box.height / 2 : box.left + box.width / 2) + (current === id ? 0.2 * size : -0.2 * size);
    const first = (rowsMode ? y : x) < mid;
    return first ? id : nextStayingId(index, moving);
  }

  /**
   * In masonry the place follows from the order, so ask the layout where the
   * dragged cards would land for each place in the order and take the one under
   * the pointer. Stays where it is unless another place is clearly closer.
   */
  function masonryTarget(x: number, y: number, moving: Set<string>, current?: string | null): string | null | undefined {
    const entries = new Set<number>();
    for (let i = 0; i < count; i++) {
      const id = anyIdAt(i);
      if (id !== undefined && moving.has(id)) entries.add(i);
    }
    const hit = viewRef?.dropBefore?.(x, y, entries);
    if (!hit) return undefined;
    // A fifth of a card's width: hysteresis against hopping between two places that are about as good.
    if (hit.gain < (sized.minColumn || 120) * 0.2) return current;
    let before = hit.before;
    // Folders only count as places when the user may put things among them.
    while (before < count && !among && entry(before).type === 'folder') before++;
    while (before < count && moving.has(anyIdAt(before) ?? '')) before++;
    if (before >= count) return null;
    return anyIdAt(before);
  }

  /** The id right after the last of `moving` in the entries now, folders included; null at the end, undefined when unknown. */
  function placedBeforeAmong(moving: Set<string>): string | null | undefined {
    let last = -1;
    for (let i = 0; i < count; i++) if (anyIdAt(i) !== undefined && moving.has(anyIdAt(i)!)) last = i;
    if (last < 0) return undefined;
    return last + 1 >= count ? null : anyIdAt(last + 1);
  }

  /**
   * Puts the moving entries (items and folders) right before `before` in the
   * entries as laid out: reorders the loaded items and rederives where each
   * folder sits. Returns false when something involved is not loaded.
   */
  function placeAmong(moving: Set<string>, before: string | null): boolean {
    const tokens: { id: string; item: number }[] = [];
    for (let i = 0; i < count; i++) {
      const data = entry(i);
      if (data.type === 'folder') tokens.push({ id: data.folder.id, item: -1 });
      else tokens.push({ id: data.type === 'item' ? data.item.id : `#${itemIndex(i)}`, item: itemIndex(i) });
    }
    const taken = tokens.filter((t) => moving.has(t.id));
    if (taken.length !== moving.size) return false;
    if (before !== null && !tokens.some((t) => t.id === before)) return false;
    const rest = tokens.filter((t) => !moving.has(t.id));
    const at = before === null ? rest.length : rest.findIndex((t) => t.id === before);
    rest.splice(at < 0 ? rest.length : at, 0, ...taken);
    const order = rest.filter((t) => t.item >= 0).map((t) => t.item);
    if (shapes.length === loaded.length) shapes = Float32Array.from(order, (i) => shapes[i]);
    loaded = order.map((i) => loaded[i]);
    let items = 0;
    const nextSlots: FolderSlot[] = [];
    for (const t of rest) {
      if (t.item < 0) nextSlots.push({ id: t.id, slot: items });
      else items++;
    }
    slots = nextSlots;
    return true;
  }

  /** Items in their listed order, whichever order the selection was made in. */
  function inListOrder(ids: string[]): string[] {
    const wanted = new Set(ids);
    return loaded.flatMap((item) => (item && wanted.has(item.id) ? [item.id] : []));
  }

  const cards = () => [...(scroller?.querySelectorAll<HTMLElement>('[id^="row-"]') ?? [])];

  /** Where every visible card is now, by item or folder id. */
  function snapshot(): Map<string, DOMRect> {
    const rects = new Map<string, DOMRect>();
    for (const el of cards()) {
      const id = anyIdAt(Number(el.id.slice(4)));
      if (id) rects.set(id, el.getBoundingClientRect());
    }
    return rects;
  }

  let arrival: { before: Map<string, DOMRect> | null } | null = null;
  let arrivedIn = '';

  /**
   * Plays the arrival of a freshly loaded list: a card that was already on screen glides from where it was, and the
   * others fade in (rising a little when movement is on), one after another over the first few cards. At "none"
   * there is nothing to play.
   */
  async function playArrival(): Promise<void> {
    const pending = arrival;
    if (!pending) return;
    arrival = null;
    await tick();
    const duration = motion.duration('view');
    if (duration <= 0) return;
    const move = motion.allowsMovement;
    let fresh = 0;
    for (const el of cards()) {
      const id = anyIdAt(Number(el.id.slice(4)));
      const old = id ? pending.before?.get(id) : undefined;
      if (old && move) {
        const now = el.getBoundingClientRect();
        const dx = old.left - now.left;
        const dy = old.top - now.top;
        if (Math.abs(dx) >= 0.5 || Math.abs(dy) >= 0.5) el.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'none' }], { duration, easing: EASE });
      } else if (!old) {
        const from = move ? { opacity: 0, transform: 'translateY(10px)' } : { opacity: 0 };
        el.animate([from, { opacity: 1, transform: 'none' }], { duration, easing: EASE, delay: Math.min(fresh++, 14) * 22, fill: 'backwards' });
      }
    }
  }

  /**
   * Changes the list and slides every visible card from where it was to where
   * it now is (FLIP, transform only). Safe to call again mid-slide: cards
   * start from where they are drawn, not from where they were going.
   */
  let slideCount = 0;
  async function slide(change: () => void): Promise<void> {
    const before = new Map<string, DOMRect>();
    for (const el of cards()) {
      const id = anyIdAt(Number(el.id.slice(4)));
      if (id) before.set(id, el.getBoundingClientRect());
    }
    for (const el of cards()) for (const a of el.getAnimations()) a.cancel();
    // The cards slide on their own; the masonry slots must not glide as well.
    if (scroller) scroller.dataset.reordering = '';
    change();
    await tick();
    const duration = motion.duration('view');
    const sliding: Animation[] = [];
    if (duration > 0) {
      for (const el of cards()) {
        const id = anyIdAt(Number(el.id.slice(4)));
        const old = id ? before.get(id) : undefined;
        if (!old) continue;
        const now = el.getBoundingClientRect();
        const dx = old.left - now.left;
        const dy = old.top - now.top;
        if (Math.abs(dx) < 0.5 && Math.abs(dy) < 0.5) continue;
        sliding.push(el.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'none' }], { duration, easing: EASE }));
      }
    }
    // The masonry may glide its slots again once the cards have stopped, not after a guessed time. Only the latest
    // slide clears the mark: an earlier one is cancelled by it and settles at once.
    const mine = ++slideCount;
    void Promise.allSettled(sliding.map((a) => a.finished)).then(() => {
      if (mine === slideCount && scroller && !dragging) delete scroller.dataset.reordering;
    });
  }

  /** Puts the moving items right before `before` in the loaded list and shapes. Returns false when some are not loaded. */
  function placeLocally(moving: Set<string>, before: string | null): boolean {
    thumbLog.add('REORDER', { moving: [...moving].map((id) => id.slice(0, 6)), before: before?.slice(0, 6) ?? 'end', first: loaded.slice(0, 4).map((i) => i?.id.slice(0, 6)) });
    const slots = loaded.map((_, i) => i);
    const isMoving = (i: number) => !!loaded[i] && moving.has(loaded[i]!.id);
    const taken = slots.filter(isMoving);
    if (taken.length !== moving.size) return false;
    if (before !== null && !loaded.some((i) => i?.id === before)) return false;
    const rest = slots.filter((i) => !isMoving(i));
    const at = before === null ? rest.length : rest.findIndex((i) => loaded[i]?.id === before);
    rest.splice(at < 0 ? rest.length : at, 0, ...taken);
    if (shapes.length === loaded.length) shapes = Float32Array.from(rest, (i) => shapes[i]);
    loaded = rest.map((i) => loaded[i]);
    return true;
  }

  /** The id right after the last of `moving` in the list now: where they were put. */
  function placedBefore(moving: Set<string>): string | null | undefined {
    let last = -1;
    loaded.forEach((item, i) => {
      if (item && moving.has(item.id)) last = i;
    });
    if (last < 0) return undefined;
    if (last + 1 >= loaded.length) return null;
    return loaded[last + 1]?.id;
  }

  /** Saves a move made among the items and folders; the view then keeps its folders where the user put them. */
  async function saveAmong(ids: string[], before: string | null | undefined, pin: string[] | null): Promise<void> {
    try {
      if (before === undefined) await library.refresh();
      else {
        if (pin) await api.reorderItems(library.currentId, pin, null);
        await api.reorderItems(library.currentId, ids, before);
      }
      if (view.folders !== 'among' && before !== undefined) view.setFolders('among');
    } catch (err) {
      toasts.show(errorText(err));
      await library.refresh();
    }
    forceAmong = false;
  }

  async function saveOrder(ids: string[], before: string | null | undefined): Promise<void> {
    try {
      if (before === undefined) await library.refresh();
      else await api.reorderItems(library.currentId, ids, before);
    } catch (err) {
      toasts.show(errorText(err));
      await library.refresh();
    }
  }

  /** Keyboard move (Alt + arrows): in place, slid, then saved. */
  async function reorder(ids: string[], before: string | null): Promise<void> {
    const ordered = inListOrder(ids);
    const moving = new Set(ids);
    let known = false;
    await slide(() => (known = placeLocally(moving, before)));
    await saveOrder(ordered.length > 0 ? ordered : ids, known ? before : undefined);
  }

  /** Why the order cannot be changed here, as a message key. */
  function reorderHint(): string {
    if (zone !== 'public' || locked) return 'list.reorder.zone';
    return 'list.reorder.manual';
  }

  /** Alt + arrows: one place earlier or later, the keyboard way of dragging. */
  function nudge(delta: -1 | 1): void {
    if (!reorderable) return;
    const ids = selection.size > 0 ? inListOrder([...selection.ids]) : inListOrder(idAt(active) ? [idAt(active)!] : []);
    if (ids.length === 0) return;
    const moving = new Set(ids);
    const places = ids.map((id) => entryOfItem(loaded.findIndex((i) => i?.id === id)));
    let before: string | null | undefined;
    if (delta === -1) {
      const data = entry(Math.min(...places) - 1);
      if (data.type !== 'item') return;
      before = data.item.id;
    } else {
      const next = Math.max(...places) + 1;
      if (next >= count || entry(next).type !== 'item') return;
      before = nextStayingId(next, moving);
      if (before === undefined) return;
    }
    void reorder(ids, before);
    active = Math.max(0, Math.min(count - 1, active + delta));
    void tick().then(() => viewRef?.ensureVisible(active));
  }

  let dragging = false;
  if (DEVTOOLS) listenForDragDebug();

  /** What the diagnostic overlay shows for one frame of a drag: cards, tolerance zones, candidate places and the pointer. */
  function debugMarks(point: { x: number; y: number }, decidedPoint: { x: number; y: number } | null, moving: Set<string>, placed: string | null | undefined): Mark[] {
    const marks: Mark[] = [];
    for (const el of cards()) {
      const r = el.getBoundingClientRect();
      const id = anyIdAt(Number(el.id.slice(4)));
      const mine = id !== undefined && moving.has(id);
      marks.push({ kind: 'rect', x: r.left, y: r.top, w: r.width, h: r.height, color: mine ? '#ff9100' : '#00e5ff', width: mine ? 3 : 1, dash: mine, label: el.id.slice(4) });
      // The "before / after" split of every card and the sticky band around it: a fifth of the card toward where the drag is now.
      if (mode !== 'masonry' && id !== undefined && !mine) {
        const size = rowsMode ? r.height : r.width;
        const mid = rowsMode ? r.top + r.height / 2 : r.left + r.width / 2;
        const shift = placed === id ? 0.2 * size : -0.2 * size;
        const [a, b] = [mid, mid + shift].sort((p, q) => p - q);
        if (rowsMode) marks.push({ kind: 'rect', x: r.left, y: a, w: r.width, h: Math.max(1, b - a), color: '#ff00e5', fill: 'rgba(255,0,229,0.28)' });
        else marks.push({ kind: 'rect', x: a, y: r.top, w: Math.max(1, b - a), h: r.height, color: '#ff00e5', fill: 'rgba(255,0,229,0.28)' });
        marks.push(rowsMode ? { kind: 'line', x1: r.left, y1: mid + shift, x2: r.right, y2: mid + shift, color: '#ffea00', width: 2 } : { kind: 'line', x1: mid + shift, y1: r.top, x2: mid + shift, y2: r.bottom, color: '#ffea00', width: 2 });
      }
    }
    if (mode === 'masonry' && viewRef?.dropBefore) {
      const entries = new Set<number>();
      for (let i = 0; i < count; i++) {
        const id = anyIdAt(i);
        if (id !== undefined && moving.has(id)) entries.add(i);
      }
      const trace: { x: number; y: number; w: number; h: number; before: number; score: number }[] = [];
      const hit = viewRef.dropBefore(point.x, point.y, entries, trace);
      for (const c of trace) {
        const chosen = hit?.before === c.before;
        marks.push({ kind: 'rect', x: c.x, y: c.y, w: c.w, h: c.h, color: chosen ? '#76ff03' : '#ffea00', width: chosen ? 4 : 1, dash: !chosen, fill: chosen ? 'rgba(118,255,3,0.18)' : undefined, label: chosen ? `before ${c.before} (${Math.round(c.score)}px)` : undefined });
      }
      if (hit) marks.push({ kind: 'text', x: point.x + 14, y: point.y + 24, text: `gain ${Math.round(hit.gain)}px (needs ${Math.round((sized.minColumn || 120) * 0.2)})`, color: '#76ff03' });
    }
    marks.push({ kind: 'line', x1: point.x - 14, y1: point.y, x2: point.x + 14, y2: point.y, color: '#ff1744', width: 2 });
    marks.push({ kind: 'line', x1: point.x, y1: point.y - 14, x2: point.x, y2: point.y + 14, color: '#ff1744', width: 2 });
    if (decidedPoint) marks.push({ kind: 'circle', x: decidedPoint.x, y: decidedPoint.y, r: 14, color: '#ffffff', width: 2 });
    marks.push({ kind: 'text', x: point.x + 14, y: point.y - 10, text: `placed before: ${placed === undefined ? '?' : (placed ?? 'end')}`, color: '#ffffff' });
    return marks;
  }

  /**
   * Press, hold and move on a card: a lifted copy follows the pointer on a
   * spring (a little late, leaning into the motion) while the others make
   * room where it would land, so a drop needs no further reshuffle. Nothing
   * is selected by dragging.
   */
  function startDrag(event: PointerEvent): void {
    if (event.button !== 0 || event.pointerType === 'touch' || dragging) return;
    const target = event.target as Element;
    const source = target.closest<HTMLElement>('[id^="row-"]');
    if (!source || !scroller?.contains(source) || target.closest('button, input, a')) return;
    const sourceId = anyIdAt(Number(source.id.slice(4)));
    if (!sourceId) return;
    if (event.ctrlKey || event.metaKey) {
      if (entry(Number(source.id.slice(4))).type === 'item') startSwipe(event, source);
      return;
    }
    // A folder can be dragged to another place among the items, not into another folder.
    const sourceIsFolder = entry(Number(source.id.slice(4))).type === 'folder';
    if (sourceIsFolder && (!reorderable || !library.current)) return;
    const [startX, startY] = [event.clientX, event.clientY];
    const box = source.getBoundingClientRect();
    const grab = { x: startX - box.left, y: startY - box.top };
    const lively = motion.duration('view') > 0;

    let ghost: HTMLElement | null = null;
    let ids: string[] = [];
    let moving = new Set<string>();
    let original: { loaded: typeof loaded; shapes: typeof shapes; slots: typeof slots } | null = null;
    let point = { x: startX, y: startY };
    let folderEl: Element | null = null;
    let placed: string | null | undefined;
    /** Folders that sat after the items: pinned there first, so that moving one leaves the others at the end. */
    let pinFolders: string[] | null = null;
    let decidedAt = 0;
    let decidedPoint: { x: number; y: number } | null = null;
    let frame = 0;
    // The copy's own motion: position, velocity, lean and size, each on a spring.
    const body = { x: box.left, y: box.top, vx: 0, vy: 0, lean: 0, scale: 1, scaleV: 0, fade: 1, w: box.width, h: box.height };
    // Cards shrink to a small chip under the pointer, so the gap they leave stays in view; rows only lift a touch.
    const lifted = rowsMode ? 1 : 0.45;
    let aim = { x: box.left, y: box.top, scale: lifted, fade: 1, w: box.width, h: box.height };
    let last = performance.now();
    let settling: 'drop' | 'cancel' | null = null;
    let settleUntil = 0;
    let glide: { from: { x: number; y: number }; at: number } | null = null;

    const mark = () => {
      for (const el of cards()) {
        const id = anyIdAt(Number(el.id.slice(4)));
        if (id && moving.has(id)) el.setAttribute('data-moving', '');
        else el.removeAttribute('data-moving');
      }
    };
    const unmark = () => cards().forEach((el) => el.removeAttribute('data-moving'));

    /** Where the dragged card is drawn right now, slide included. */
    const landing = () => {
      const card = cards().find((el) => anyIdAt(Number(el.id.slice(4))) === sourceId);
      // The card itself, as drawn: still sliding into place if a reorder is under way.
      return card?.getBoundingClientRect() ?? null;
    };
    let settleTo: 'slot' | 'folder' = 'slot';
    let lastRect = { x: box.left, y: box.top, w: box.width, h: box.height };

    const spring = (now: number) => {
      const dt = Math.min(0.032, (now - last) / 1000);
      last = now;
      if (!ghost) return;
      if (!settling) aim = { ...aim, x: point.x - grab.x, y: point.y - grab.y };
      else {
        // Re-aimed every frame at the place as it is now, so a reflow retargets the landing instead of cutting it short.
        if (settleTo === 'folder' && folderEl?.isConnected) {
          const r = folderEl.getBoundingClientRect();
          lastRect = { x: r.left + r.width / 2 - box.width / 2, y: r.top + r.height / 2 - box.height / 2, w: box.width, h: box.height };
        } else if (settleTo === 'slot') {
          const r = landing();
          if (r) lastRect = { x: r.left, y: r.top, w: r.width, h: r.height };
        }
        aim = { ...aim, ...lastRect };
      }
      if (rowsMode) {
        // Rows are not lifted: they follow the pointer, and on a drop just glide to their place.
        if (!settling) Object.assign(body, { x: aim.x, y: aim.y });
        else {
          if (!glide) glide = { from: { x: body.x, y: body.y }, at: now };
          const p = lively ? Math.min(1, (now - glide.at) / 200) : 1;
          const e = 1 - (1 - p) ** 3;
          body.x = glide.from.x + (aim.x - glide.from.x) * e;
          body.y = glide.from.y + (aim.y - glide.from.y) * e;
        }
        Object.assign(body, { scale: 1, lean: 0, vx: 0, vy: 0 });
      } else if (lively) {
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
        // Close to its place the copy rides it: no tail to wait out, and a scroll or reflow is followed at once.
        if (settling && Math.hypot(aim.x - body.x, aim.y - body.y) < 5 && Math.hypot(body.vx, body.vy) < 200) {
          const pull = Math.min(1, dt * 40);
          body.x += (aim.x - body.x) * pull;
          body.y += (aim.y - body.y) * pull;
          body.vx *= 1 - pull;
          body.vy *= 1 - pull;
        }
        const lean = Math.max(-6, Math.min(6, body.vx * 0.005));
        body.lean += (lean - body.lean) * Math.min(1, dt * 12);
      } else {
        Object.assign(body, { x: aim.x, y: aim.y, scale: aim.scale, lean: 0, vx: 0, vy: 0 });
      }
      // Size follows the place it is going to, so a zoom or reflow never leaves a jump at the end.
      const sizeStep = lively ? Math.min(1, dt * (settling ? 18 : 11)) : 1;
      body.w += ((settling ? aim.w : box.width) - body.w) * sizeStep;
      body.h += ((settling ? aim.h : box.height) - body.h) * sizeStep;
      ghost.style.width = `${body.w}px`;
      ghost.style.height = `${body.h}px`;
      ghost.style.transform = `translate3d(${body.x}px, ${body.y}px, 0) rotate(${body.lean}deg) scale(${body.scale})`;
      body.fade += (aim.fade - body.fade) * (lively ? Math.min(1, dt * (settling ? 18 : 12)) : 1);
      ghost.style.opacity = String(body.fade);
    };

    const place = () => {
      const under = document.elementFromPoint(point.x, point.y);
      const next = under?.closest('[data-drop-folder]') ?? null;
      const usable = !sourceIsFolder && next && next.getAttribute('data-drop-folder') !== library.currentId ? next : null;
      if (usable !== folderEl) {
        folderEl?.removeAttribute('data-drop-active');
        usable?.setAttribute('data-drop-active', '');
        folderEl = usable;
      }
      const now = performance.now();
      if (usable || !reorderable || now - decidedAt < 70) return;
      // Once the others have made room, wait for the pointer to really move before choosing again.
      if (decidedPoint && Math.hypot(point.x - decidedPoint.x, point.y - decidedPoint.y) < 14) return;
      const before = reorderTarget(under, point.x, point.y, moving, placed);
      if (before === undefined || before === placed) return;
      decidedAt = now;
      decidedPoint = { ...point };
      placed = before;
      void slide(() => void (among ? placeAmong(moving, before) : placeLocally(moving, before)));
    };

    const loop = (now: number) => {
      if (!ghost) return;
      if (!settling && scroller) {
        const view = scroller.getBoundingClientRect();
        if (point.y < view.top + EDGE) scroller.scrollTop -= 14;
        else if (point.y > view.bottom - EDGE) scroller.scrollTop += 14;
        place();
      }
      spring(now);
      mark();
      if (DEVTOOLS && dragDebug.on) drawMarks(debugMarks(point, decidedPoint, moving, placed));
      // Done only on arrival: in place, at rest, at its own size and upright. The time limit is a safety net, not a cut.
      const arrived =
        Math.hypot(aim.x - body.x, aim.y - body.y) < 0.2 &&
        Math.abs(body.vx) + Math.abs(body.vy) < 6 &&
        (rowsMode || Math.abs(aim.scale - body.scale) < 0.01) &&
        Math.abs(aim.fade - body.fade) < 0.03 &&
        Math.abs(aim.w - body.w) + Math.abs(aim.h - body.h) < 1 &&
        Math.abs(body.lean) < 0.05;
      // Never hand over while the real card is still sliding: it would jump when the copy goes.
      const sliding = cards().some((el) => anyIdAt(Number(el.id.slice(4))) === sourceId && el.getAnimations().some((a) => !(a instanceof CSSTransition)));
      const done = settling && ((arrived && !sliding) || now > settleUntil);
      if (done) return finish();
      frame = requestAnimationFrame(loop);
    };

    /** A faint ring that swells a few pixels and fades where a card has just landed. */
    const ripple = () => {
      const rect = landing();
      if (!rect || rowsMode || settling !== 'drop' || folderEl || motion.duration('view') === 0) return;
      const ring = document.createElement('div');
      ring.className = 'landing-ripple';
      Object.assign(ring.style, { left: `${rect.left}px`, top: `${rect.top}px`, width: `${rect.width}px`, height: `${rect.height}px` });
      document.body.append(ring);
      ring.animate(
        [
          { opacity: 0.45, transform: 'scale(1)' },
          { opacity: 0, transform: `scale(${1 + 14 / Math.max(rect.width, 80)}, ${1 + 14 / Math.max(rect.height, 80)})` },
        ],
        { duration: motion.duration('view') * 3, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' },
      ).finished.then(() => ring.remove(), () => ring.remove());
    };

    const finish = () => {
      // Hand over in one frame: the real card appears fully, with no fade, outline or shadow change of its own.
      const real = cards().find((el) => anyIdAt(Number(el.id.slice(4))) === sourceId);
      if (real && settling === 'drop') real.style.transition = 'none';
      ripple();
      ghost?.remove();
      ghost = null;
      unmark();
      if (real) {
        void real.offsetWidth;
        real.style.transition = '';
      }
      folderEl?.removeAttribute('data-drop-active');
      if (DEVTOOLS) clearMarks();
      document.body.classList.remove('dragging-items');
      dragging = false;
      if (scroller) delete scroller.dataset.reordering;
    };

    const begin = () => {
      dragging = true;
      // The whole selection travels when the grabbed card is in it; otherwise just the card. The selection itself stays as it was.
      ids = !sourceIsFolder && selection.ids.has(sourceId) ? inListOrder([...selection.ids]) : [sourceId];
      moving = new Set(ids);
      original = { loaded, shapes, slots };
      const foldersWereLast = foldersLast;
      const folderIdsAtStart = folders.map((f) => f.id);
      if (sourceIsFolder && !among) {
        // Lay the folders out as they are now, so the dragged one can leave its place.
        slots = folders.map((f) => ({ id: f.id, slot: foldersLast ? total : 0 }));
        forceAmong = true;
      }
      pinFolders = foldersWereLast ? folderIdsAtStart : null;
      placed = among ? placedBeforeAmong(moving) : placedBefore(moving);
      const copy = source.cloneNode(true) as HTMLElement;
      copy.removeAttribute('id');
      copy.querySelectorAll('[id]').forEach((el) => el.removeAttribute('id'));
      copy.removeAttribute('data-moving');
      ghost = document.createElement('div');
      ghost.className = 'drag-ghost-card';
      Object.assign(ghost.style, {
        width: `${box.width}px`,
        height: `${box.height}px`,
        // Shrinks and grows around the spot that was grabbed.
        transformOrigin: `${grab.x}px ${grab.y}px`,
      });
      ghost.append(copy);
      if (ids.length > 1) {
        const badge = document.createElement('span');
        badge.className = 'drag-badge';
        badge.textContent = String(ids.length);
        ghost.append(badge);
      }
      document.body.append(ghost);
      document.body.classList.add('dragging-items');
      if (scroller) scroller.dataset.reordering = '';
      last = performance.now();
      frame = requestAnimationFrame(loop);
    };

    const settle = (kind: 'drop' | 'cancel', to: { x: number; y: number }, fade = 1, scale = 1) => {
      settling = kind;
      // The lift shadow melts away on the way down, so the copy matches the card it lands on.
      ghost?.classList.add('settling');
      aim = { ...aim, x: to.x, y: to.y, scale, fade };
      settleUntil = performance.now() + 4000;
    };

    const stop = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
      window.removeEventListener('keydown', key, true);
    };

    const move = (e: PointerEvent) => {
      point = { x: e.clientX, y: e.clientY };
      if (!ghost && Math.hypot(point.x - startX, point.y - startY) >= DRAG_START) begin();
    };

    const up = () => {
      stop();
      if (!ghost) return;
      // The click that ends a drag must not select or open anything.
      const swallow = (c: Event) => c.stopPropagation();
      window.addEventListener('click', swallow, { capture: true, once: true });
      setTimeout(() => window.removeEventListener('click', swallow, true), 0);
      const folder = folderEl?.getAttribute('data-drop-folder');
      // Dropped on the folder they already sit in: say so and send the copy back to where it was picked up.
      if (folder && ids.every((id) => loaded.find((item) => item?.id === id)?.folderId === folder)) {
        toasts.show(t('move.already', { count: ids.length }));
        forceAmong = false;
        settle('cancel', { x: box.left, y: box.top });
        return;
      }
      if (folder) {
        settleTo = 'folder';
        const rect = folderEl!.getBoundingClientRect();
        settle('drop', { x: rect.left + rect.width / 2 - box.width / 2, y: rect.top + rect.height / 2 - box.height / 2 }, 0, 0.25);
        void moveInto(ids, folder);
        return;
      }
      // Already in place: just settle into the gap.
      // Dropped in the list without a way to keep the new place: say why instead of just sliding back.
      if (!reorderable) toasts.show(t(reorderHint()));
      const after = among ? placedBeforeAmong(moving) : placedBefore(moving);
      const unchanged =
        original &&
        original.loaded.every((item, i) => item?.id === loaded[i]?.id) &&
        original.slots.length === slots.length &&
        original.slots.every((s, i) => s.id === slots[i].id && s.slot === slots[i].slot);
      if (reorderable && !unchanged) void (among ? saveAmong(sourceIsFolder ? ids : inListOrder(ids), after, pinFolders) : saveOrder(inListOrder(ids), after));
      else forceAmong = false;
      const rect = landing() ?? box;
      settle('drop', { x: rect.left, y: rect.top });
    };

    const key = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.stopPropagation();
      stop();
      if (!ghost) return;
      const swallow = (c: Event) => c.stopPropagation();
      window.addEventListener('click', swallow, { capture: true, once: true });
      setTimeout(() => window.removeEventListener('click', swallow, true), 0);
      // Everything goes back where it was, the copy included.
      if (original && original.loaded.some((item, i) => item?.id !== loaded[i]?.id)) {
        const back = original;
        void slide(() => {
          loaded = back.loaded;
          shapes = back.shapes;
          slots = back.slots;
        });
      }
      forceAmong = false;
      settle('cancel', { x: box.left, y: box.top });
    };

    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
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

  function itemContext(index: number, tools: SelectionTools): MenuContext {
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
      selection: tools,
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
    if (target) editItemTitle(target.id, target.title, target.name);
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

  function backgroundContext(tools: SelectionTools): MenuContext {
    return {
      selection: tools,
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
    else if (data.type === 'item') {
      void selectionTools(index).then((tools) => contextMenu.open(x, y, 'item', itemContext(index, tools)));
    }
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
    const [x, y] = [event.clientX, event.clientY];
    void selectionTools().then((tools) => contextMenu.open(x, y, 'background', backgroundContext(tools)));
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
    if (swiped) return;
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
    // While something is selected, a plain click on a file picks or drops it: that is plainly what is wanted, and
    // opening the viewer in the middle of choosing would be a surprise.
    if (plain && id && selection.size > 0 && !(event.target as Element).closest('button, input, a')) {
      selection.toggle(id, index);
      return;
    }
    // A click on the file itself goes straight to its detail view (a setting), not on its buttons.
    const target = event.target as Element;
    if (plain && id && settings.openOnClick && !target.closest('button, input, a')) open(index);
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

  /** A plain click on empty space clears the selection and the highlighted card. */
  function onBackgroundClick(event: MouseEvent): void {
    if (event.button !== 0 || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const target = event.target as Element;
    if (target.closest('[id^="row-"], button, input, a, select, textarea, .summary')) return;
    if (selection.size > 0) selection.clear();
    // Nothing stays highlighted either; the arrow keys start again from the top.
    active = -1;
  }

  const containerAttrs = $derived({
    tabindex: 0,
    'aria-label': t('list.label'),
    'aria-describedby': 'grid-help',
    'aria-activedescendant': count > 0 && active >= 0 ? `row-${active}` : undefined,
    onkeydown: onKeydown,
    onpointerdown: startDrag,
    ondragstart: (e: DragEvent) => e.preventDefault(),
  });
</script>

{#if locked && library.current}
  <div class="middle"><UnlockPanel folder={library.current} /></div>
{:else}
  <div class="content" role="presentation" oncontextmenu={onBackgroundContext} onclick={onBackgroundClick}>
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

    {#if galaxyOn}
      <Galaxy demo={galaxy.demo} />
    {:else if orbit}
      <RootOrbit
        {folders}
        onOpen={(f) => library.navigate(f.id)}
        onContext={(e, f) => {
          e.preventDefault();
          contextMenu.open(e.clientX, e.clientY, 'folder', folderContext(f));
        }}
      />
    {:else if !rowsMode && !inlineFolders && !rootPending}
      <FolderStrip
        {folders}
        onOpen={(f) => library.navigate(f.id)}
        onContext={(e, f) => {
          e.preventDefault();
          contextMenu.open(e.clientX, e.clientY, 'folder', folderContext(f));
        }}
      />
    {/if}

    {#if orbit || galaxyOn}
      <!-- The galaxy or the orbit screen above is the whole view. -->
    {:else if ready && count === 0 && (rowsMode || folders.length === 0)}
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
        {:else if !hasSubfolders}
          <EmptyState icon="folder" title={t('empty.folder')} body={t('empty.folderBody')} />
        {/if}
      </div>
    {:else if count > 0}
      <div class={['listbox', { framed }]} bind:this={listboxEl}>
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
      {#if paged}
        <nav class="pager" aria-label={t('pager.label')}>
          <button class="btn icon ghost" type="button" title={t('pager.first')} aria-label={t('pager.first')} disabled={page === 0} onclick={() => void goToPage(0)}>
            <span class="flip"><Icon name="chevron" size={16} /></span><span class="flip second"><Icon name="chevron" size={16} /></span>
          </button>
          <button class="btn icon ghost" type="button" title={t('pager.prev')} aria-label={t('pager.prev')} disabled={page === 0} onclick={() => void goToPage(page - 1)}>
            <span class="flip"><Icon name="chevron" size={16} /></span>
          </button>
          <label class="where">
            <span class="visually-hidden">{t('pager.go')}</span>
            <input
              type="number"
              min="1"
              max={pages}
              value={page + 1}
              aria-label={t('pager.go')}
              onchange={(e) => {
                const n = e.currentTarget.valueAsNumber;
                void goToPage(Number.isFinite(n) ? n - 1 : page);
                e.currentTarget.value = String(Math.min(pages, Math.max(1, Number.isFinite(n) ? n : page + 1)));
              }}
            />
            <span aria-live="polite">{t('pager.page', { page: page + 1, pages })}</span>
          </label>
          <button class="btn icon ghost" type="button" title={t('pager.next')} aria-label={t('pager.next')} disabled={page >= pages - 1} onclick={() => void goToPage(page + 1)}>
            <Icon name="chevron" size={16} />
          </button>
          <button class="btn icon ghost" type="button" title={t('pager.last')} aria-label={t('pager.last')} disabled={page >= pages - 1} onclick={() => void goToPage(pages - 1)}>
            <Icon name="chevron" size={16} /><Icon name="chevron" size={16} />
          </button>
          <span class="span">{t('pager.range', { from: base + 1, to: base + count, total: allEntries })}</span>
        </nav>
      {/if}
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
  .pager {
    display: flex;
    align-items: center;
    justify-content: center;
    flex-wrap: wrap;
    gap: 4px;
    font-size: 13px;
    color: var(--text-2);
  }
  .pager .btn {
    display: inline-flex;
  }
  .flip {
    display: inline-flex;
    rotate: 180deg;
  }
  .flip.second {
    margin-left: -10px;
  }
  .where {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    margin: 0 6px;
  }
  .where input {
    width: 64px;
    padding: 4px 6px;
    color: var(--text);
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    font: inherit;
    font-variant-numeric: tabular-nums;
  }
  .span {
    margin-left: 10px;
    color: var(--text-3);
  }
  .framed {
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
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
