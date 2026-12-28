/**
 * What the file list holds and where everything is: the loaded items, the folders among them, the page on screen, and
 * the way from an entry's index to the item or folder it is. Drawing is the views' work, and ItemList ties them together.
 */
import { tick } from 'svelte';
import { LOOK } from '../../components/views/look';
import type { RowData } from '../../components/ItemRow.svelte';
import type { NavKey } from '../../components/views/types';
import { api } from '../api';
import type { FolderSlot, Item, ItemQuery, ZoneKind } from '../api/types';
import { DEVTOOLS } from '../devtools';
import { galaxy } from '../state/galaxy.svelte';
import { library } from '../state/library.svelte';
import { selection } from '../state/selection.svelte';
import { settings } from '../state/settings.svelte';
import { view } from '../state/view.svelte';
import { viewer } from '../state/viewer.svelte';
import { zoom } from '../state/zoom.svelte';
import { guardOf } from '../zones';

export const PAGE = 100;
/** Height / width of a folder card in masonry: the preview of a card in the cards view, so a folder is as big as a file. */
const FOLDER_SHAPE = 10 / 16;
/** Narrowest card Ctrl + wheel can reach. */
const MIN_CARD = 110;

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

export class ListModel {
  total = $state(0);
  loaded = $state.raw<(Item | undefined)[]>([]);
  shapes = $state.raw<Float32Array>(new Float32Array(0));
  ready = $state(false);
  active = $state(0);
  scroller = $state<HTMLDivElement>();
  viewRef = $state<{
    ensureVisible(i: number): void;
    step(i: number, k: NavKey): number;
    dropBefore?(
      x: number,
      y: number,
      moving: Set<number>,
      trace?: { x: number; y: number; w: number; h: number; before: number; score: number }[],
    ): { before: number; gain: number } | undefined;
  }>();
  private requested = new Set<number>();
  generation = 0;

  /** The layout's look with the user's card size applied. */
  sized = $derived({ ...LOOK, minColumn: Math.round(LOOK.minColumn * zoom.factor) });
  mode = $derived(view.mode);
  rowsMode = $derived(this.mode === 'list' || this.mode === 'headlines');
  /** The box around the view, to bring a new one in. */
  listboxEl = $state<HTMLElement>();
  locked = $derived(library.current?.locked ?? false);
  /** Private for a folder of Public with a password of its own: the same rules apply in it. */
  zone: ZoneKind = $derived(library.current ? guardOf(library.current) : 'public');
  /** Protected as soon as one selected item is, wherever it is listed. */
  selectionZone: ZoneKind = $derived(
    this.zone !== 'public'
      ? this.zone
      : this.loaded.flatMap((i) => (i && selection.ids.has(i.id) ? [guardOf(i)] : [])).find((zone) => zone !== 'public') ?? 'public',
  );
  childFolders = $derived(
    library.filtering || view.folders === 'none'
      ? []
      : library.current
        ? library.current.children
        : library.tree,
  );
  /** While a folder is being dragged, the folders are laid out among the items even before the view says so. */
  forceAmong = $state(false);
  /** Folders the user placed by hand among the items: only in the manual order. */
  among = $derived(
    view.ordering === 'manual' && (view.folders === 'among' || this.forceAmong) && !!library.current,
  );
  /** Where each subfolder sits among the items, in sequence order; only read in `among`. */
  slots = $state.raw<FolderSlot[]>([]);
  folders = $derived.by(() => {
    if (!this.among) return this.childFolders;
    const byId = new Map(this.childFolders.map((f) => [f.id, f]));
    const placed = this.slots.flatMap((s) => (byId.has(s.id) ? [byId.get(s.id)!] : []));
    const known = new Set(placed.map((f) => f.id));
    return [...placed, ...this.childFolders.filter((f) => !known.has(f.id))];
  });
  /**
   * "This folder is empty" is wrong for a folder whose items sit in
   * subfolders, even when this view does not list those subfolders.
   */
  hasSubfolders = $derived(
    (library.current ? library.current.children : library.tree).length > 0,
  );
  folderEntries = $derived(this.folders.length);
  foldersLast = $derived(view.folders === 'last' && !this.among);
  /** The galaxy view, or the example galaxy, takes the place of the list. */
  galaxyOn = $derived(this.mode === 'galaxy' || (DEVTOOLS && galaxy.demo));
  /** The root with only its folders showing gets a screen of its own in the card views. */
  atBareRoot = $derived(!library.current && !library.filtering && !this.rowsMode && this.folders.length > 0 && settings.rootOrbit);
  orbit = $derived(this.atBareRoot && this.ready && this.total === 0);
  /** Until the list says whether the root has files of its own, neither layout is drawn: one frame of the grid before the orbit looked wrong. */
  rootPending = $derived(this.atBareRoot && !this.ready);
  /** For each folder, how many items come before it: 0 at the start, all of them at the end. */
  folderSlot = $derived.by(() => {
    if (this.folderEntries === 0) return [] as number[];
    if (!this.among) return this.folders.map(() => (this.foldersLast ? this.total : 0));
    const placed = new Map(this.slots.map((s) => [s.id, s.slot]));
    let floor = 0;
    return this.folders.map((f) => (floor = Math.min(this.total, Math.max(floor, placed.get(f.id) ?? 0))));
  });
  /** Entry index of every folder, ascending. */
  folderPos = $derived(this.folderSlot.map((slot, k) => slot + k));
  // Folders at the end or among the items wait for them, or they would jump down the page.
  waitsForItems = $derived(this.foldersLast || this.among);
  /** Every entry of the list, folders and items, however many pages it is cut into. */
  allEntries = $derived((this.waitsForItems && !this.ready) || this.rootPending ? 0 : this.folderEntries + this.total);
  // Pages: the view shows `count` entries, starting at entry `base` of the whole list. Everything below that takes an
  // index (the cards, the keys, the selection) works inside the page; only these few functions reach past it.
  pageSize = $derived(settings.pageSizeFor(this.mode));
  paged = $derived(this.pageSize > 0 && this.allEntries > this.pageSize);
  pages = $derived(this.paged ? Math.ceil(this.allEntries / this.pageSize) : 1);
  pageNo = $state(0);
  /** The query the current page belongs to. */
  pageKey = '';
  goToPage = async (next: number): Promise<void> => {
    const to = Math.max(0, Math.min(this.pages - 1, Math.round(next)));
    if (to === this.page) return;
    this.pageNo = to;
    this.active = 0;
    selection.clear();
    await tick();
    this.scroller?.scrollTo(0, 0);
  };

  page = $derived(Math.min(this.pageNo, this.pages - 1));
  base = $derived(this.paged ? this.page * this.pageSize : 0);
  count = $derived(this.paged ? Math.min(this.pageSize, this.allEntries - this.base) : this.allEntries);
  /** Index among the items of the entry at `index`. */
  itemIndex = (index: number): number => index + this.base - below(this.folderPos, index + this.base);
  /** Entry index of the item at `item`. */
  entryOfItem = (item: number): number => item + below(this.folderSlot, item, true) - this.base;
  allShapes = $derived.by(() => {
    if (this.folderEntries === 0) return this.shapes;
    // Until every item's shape is here, folders after some items have no place yet.
    if (this.waitsForItems && this.shapes.length < this.total) return this.shapes;
    const all = new Float32Array(this.folderEntries + this.shapes.length);
    let from = 0;
    let to = 0;
    this.folderPos.forEach((pos) => {
      all.set(this.shapes.subarray(from, from + pos - to), to);
      from += pos - to;
      to = pos;
      all[to++] = FOLDER_SHAPE;
    });
    all.set(this.shapes.subarray(from), to);
    return all;
  });
  entryShapes = $derived(this.paged ? this.allShapes.subarray(this.base, this.base + this.count) : this.allShapes);
  query = $derived<ItemQuery>({
    folderId: library.currentId,
    text: library.text,
    ...library.queryTags(),
    sort: view.ordering,
    seed: view.shuffleSeed ?? 0,
    hiddenKinds: settings.hiddenTypes,
    deep: view.subitems === 'on',
  });

  loadPage = (n: number): void => {
    if (this.requested.has(n)) return;
    this.requested.add(n);
    const gen = this.generation;
    api.listItems(this.query, n * PAGE, PAGE).then((result) => {
      if (gen !== this.generation) return;
      const items = this.loaded.slice();
      result.items.forEach((item, i) => (items[n * PAGE + i] = item));
      this.loaded = items;
    });
  };

  /** The rows on screen, and whether a new list is still on its way (pages asked for now would land in the old one). */
  seen = { start: 0, end: 0 };
  reloading = false;

  onRange = (start: number, end: number): void => {
    this.seen = { start, end };
    if (this.reloading) return;
    const first = Math.max(0, this.itemIndex(start));
    const last = Math.min(this.total, this.itemIndex(end)) - 1;
    if (last < first) return;
    for (let p = Math.floor(first / PAGE); p <= Math.floor(last / PAGE); p++) this.loadPage(p);
  };

  entry = (position: number): RowData => {
    const index = position + this.base;
    const folder = below(this.folderPos, index);
    if (this.folderPos[folder] === index) return { type: 'folder', folder: this.folders[folder] };
    const item = this.loaded[index - folder];
    return item ? { type: 'item', item } : { type: 'loading' };
  };

  /** Id of an item or, where folders can be placed by hand, of a folder; undefined while loading. */
  anyIdAt = (index: number): string | undefined => {
    const data = this.entry(index);
    if (data.type === 'item') return data.item.id;
    return data.type === 'folder' ? data.folder.id : undefined;
  };

  itemAt = (index: number): Item | undefined => {
    const data = this.entry(index);
    return data.type === 'item' ? data.item : undefined;
  };

  idAt = (index: number): string | undefined => {
    const data = this.entry(index);
    return data.type === 'item' ? data.item.id : undefined;
  };

  open = (index: number): void => {
    const data = this.entry(index);
    if (data.type === 'folder') library.navigate(data.folder.id);
    else if (data.type === 'item') viewer.index = this.itemIndex(index);
  };

  moveTo = (index: number, extend: boolean): void => {
    const next = Math.max(0, Math.min(this.count - 1, index));
    if (extend) {
      if (selection.anchor === null) selection.anchor = this.active;
      selection.extendTo(next, this.idAt);
    }
    this.active = next;
    this.viewRef?.ensureVisible(next);
  };

  /** Starts over with another query: nothing asked for earlier may land in the new list. Returns its number. */
  restart(): number {
    this.requested = new Set([0]);
    this.reloading = true;
    return ++this.generation;
  }

  toggle = (index: number): void => {
    const id = this.idAt(index);
    if (id) selection.toggle(id, index);
  };

  /** Items in their listed order, whichever order the selection was made in. */
  inListOrder(ids: string[]): string[] {
    const wanted = new Set(ids);
    return this.loaded.flatMap((item) => (item && wanted.has(item.id) ? [item.id] : []));
  }

  /** Dragging may reorder where the order is the user's own: every view, root and filtered ones included, keeps its own. */
  reorderable = $derived(view.ordering === 'manual' && this.zone === 'public' && !this.locked);

  /**
   * Ctrl + wheel: one column fewer (bigger cards) or more (smaller) per step,
   * so every step changes the size. The page itself never zooms.
   */
  zoomBy = (direction: 1 | -1): void => {
    if (!this.scroller) return;
    const { gap, pad } = this.sized;
    const inner = Math.max(1, this.scroller.clientWidth - pad * 2);
    const cols = Math.max(1, Math.floor((inner + gap) / (this.sized.minColumn + gap)));
    const wanted = Math.max(1, cols - direction);
    // Just under an exact fit, so rounding never costs a column.
    const column = Math.max(MIN_CARD, (inner + gap) / wanted - gap - 1);
    // Already as small as it goes: stay put.
    if (direction === -1 && Math.floor((inner + gap) / (column + gap)) <= cols) return;
    zoom.set(column / LOOK.minColumn);
  };
}
