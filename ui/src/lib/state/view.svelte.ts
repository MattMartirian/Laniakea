/**
 * How the item list is shown and ordered, chosen per folder. A folder without
 * its own choice uses the nearest folder above it whose choice was applied
 * to all its subfolders, then the defaults. Choices for the root and Public folders are stored with the
 * library; choices inside protected zones last for this window only, so the
 * unencrypted index never names their folders.
 */
import { api } from '../api';
import type { FolderNode, FolderPlacement, FolderView, SortKey, ViewChange, ViewMode } from '../api/types';
import { guardOf } from '../zones';
import { library, ROOT_ID } from './library.svelte';

export type Subitems = 'on' | 'off';
export type { FolderPlacement, ViewMode };

export const VIEW_MODES: ViewMode[] = ['masonry', 'cards', 'list', 'headlines', 'galaxy'];
export const SORT_KEYS: SortKey[] = ['newest', 'oldest', 'name', 'size', 'manual'];

export type Field = 'sort' | 'mode' | 'folders' | 'subitems';
type Choices = {
  sort?: SortKey;
  sortBelow?: boolean;
  mode?: ViewMode;
  modeBelow?: boolean;
  folders?: FolderPlacement;
  foldersBelow?: boolean;
  subitems?: Subitems;
  subitemsBelow?: boolean;
};

/** The choice made before per-folder views, kept as the default. */
function stored<T extends string>(key: string, allowed: readonly T[], fallback: T): T {
  const value = localStorage.getItem(key);
  return allowed.includes(value as T) ? (value as T) : fallback;
}

function descendants(node: FolderNode): FolderNode[] {
  return node.children.flatMap((child) => [child, ...descendants(child)]);
}

function pathTo(nodes: FolderNode[], id: string, trail: string[] = []): string[] | null {
  for (const node of nodes) {
    if (node.id === id) return [...trail, node.id];
    const found = pathTo(node.children, id, [...trail, node.id]);
    if (found) return found;
  }
  return null;
}

/** Only these reach the library index. */
function storable(id: string): boolean {
  if (id === ROOT_ID) return true;
  const folder = library.find(id);
  return folder !== null && guardOf(folder) === 'public';
}

class View {
  private readonly fallback = {
    mode: stored<ViewMode>('laniakea.view', VIEW_MODES, 'masonry'),
    sort: stored<SortKey>('laniakea.sort', SORT_KEYS, 'newest'),
    folders: 'first' as FolderPlacement,
    subitems: 'off' as Subitems,
  };
  own = $state<Record<string, Choices>>({});

  /** A folder, then each folder above it, then the root. */
  private chainOf(id: string): string[] {
    const path = id === ROOT_ID ? [] : (pathTo(library.tree, id) ?? [id]);
    return [...path.reverse(), ROOT_ID];
  }

  mode = $derived(this.resolve('mode') as ViewMode);
  sort = $derived(this.resolve('sort') as SortKey);
  folders = $derived(this.resolve('folders') as FolderPlacement);
  subitems = $derived(this.resolve('subitems') as Subitems);
  /** Where folders go when they are shown again. */
  private lastPlacement: FolderPlacement = 'first';

  private resolve(field: Field, folderId = library.currentId): string {
    const [here, ...above] = this.chainOf(folderId);
    const own = here ? this.own[here]?.[field] : undefined;
    if (own) return own;
    // The root has no items of its own: until told otherwise it shows what is under it.
    const inherited = this.inherited(field, above);
    if (inherited) return inherited;
    if (field === 'subitems' && here === ROOT_ID) return 'on';
    return this.fallback[field];
  }

  private inherited(field: Field, above: string[]): string | undefined {
    for (const id of above) {
      const choice = this.own[id];
      if (choice?.[field] && choice[`${field}Below`]) return choice[field];
    }
    return undefined;
  }

  async load(): Promise<void> {
    const list: FolderView[] = await api.listViews().catch(() => []);
    const own: Record<string, Choices> = {};
    for (const v of list) {
      own[v.folderId] = {
        sort: v.sort ?? undefined,
        sortBelow: v.sortBelow ?? false,
        mode: v.mode ?? undefined,
        modeBelow: v.modeBelow ?? false,
        folders: v.folders ?? undefined,
        foldersBelow: v.foldersBelow ?? false,
        subitems: v.subitems ?? undefined,
        subitemsBelow: v.subitemsBelow ?? false,
      };
    }
    this.own = own;
  }

  setMode(mode: ViewMode): void {
    this.apply('mode', mode, false);
  }

  /**
   * The seed of a shuffle the user asked for, or null for the chosen order. It lives in this window only: a shuffle
   * is something done to a list, not a way a folder is kept, and it ends when another order is picked.
   */
  shuffleSeed = $state<number | null>(null);

  /** A new random order. Each call is a different one, which then holds still while browsing. */
  shuffle(): void {
    const [seed] = crypto.getRandomValues(new Uint32Array(1));
    // Never the one it already has, and never 0 (the "no seed" of a query).
    this.shuffleSeed = seed === 0 || seed === this.shuffleSeed ? seed + 1 : seed;
  }

  /** What the list is ordered by right now. */
  get ordering(): SortKey | 'shuffle' {
    return this.shuffleSeed === null ? this.sort : 'shuffle';
  }

  setSort(sort: SortKey): void {
    this.shuffleSeed = null;
    this.apply('sort', sort, false);
  }

  setFolders(placement: FolderPlacement): void {
    this.apply('folders', placement, false);
  }

  toggleFolders(): void {
    if (this.folders !== 'none') this.lastPlacement = this.folders;
    this.setFolders(this.folders === 'none' ? this.lastPlacement : 'none');
  }

  toggleSubitems(): void {
    this.apply('subitems', this.subitems === 'on' ? 'off' : 'on', false);
  }

  /** Whether a folder, not necessarily the open one, shows these. */
  showsFolders(folderId: string): boolean {
    return this.resolve('folders', folderId) !== 'none';
  }

  showsSubitems(folderId: string): boolean {
    return this.resolve('subitems', folderId) === 'on';
  }

  /** The quick toggles of a folder's menu: this folder only. */
  toggleFor(folderId: string, field: 'folders' | 'subitems'): void {
    if (field === 'folders') {
      const shown = this.showsFolders(folderId);
      this.apply('folders', shown ? 'none' : 'first', false, folderId);
    } else {
      this.apply('subitems', this.showsSubitems(folderId) ? 'off' : 'on', false, folderId);
    }
  }

  /**
   * Sets a choice on the open folder only. With `below`, it also holds for
   * every folder under it: those drop their own choice and follow this one,
   * and so will subfolders made later.
   */
  apply(
    field: Field,
    value: SortKey | ViewMode | FolderPlacement | Subitems,
    below: boolean,
    here = library.currentId,
  ): void {
    const changes: ViewChange[] = [{ folderId: here, field, value, below }];
    if (below) {
      const node = here === library.currentId ? library.current : library.find(here);
      const nodes = node
        ? descendants(node)
        : library.tree.flatMap((zone) => [zone, ...descendants(zone)]);
      for (const node of nodes) {
        if (this.own[node.id]?.[field]) {
          changes.push({ folderId: node.id, field, value: null, below: false });
        }
      }
    }
    const own = { ...this.own };
    for (const c of changes) {
      own[c.folderId] = { ...own[c.folderId], [field]: c.value ?? undefined, [`${field}Below`]: c.below };
    }
    this.own = own;
    const toStore = changes.filter((c) => storable(c.folderId));
    if (toStore.length > 0) api.setViews(toStore).catch(() => {});
  }

  /** List and headlines show folders as rows; the grid views show them in a strip. */
  get rows(): boolean {
    return this.mode === 'list' || this.mode === 'headlines';
  }
}

export const view = new View();
