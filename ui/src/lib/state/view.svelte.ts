/**
 * How the item list is shown and ordered, chosen per folder. A folder without
 * its own choice uses the nearest folder above it that has one, then the
 * defaults. Choices for the root and Public folders are stored with the
 * library; choices inside protected zones last for this window only, so the
 * unencrypted index never names their folders.
 */
import { api } from '../api';
import type { FolderNode, FolderView, SortKey, ViewChange, ViewMode } from '../api/types';
import { library, ROOT_ID } from './library.svelte';

export type { ViewMode };

export const VIEW_MODES: ViewMode[] = ['masonry', 'cards', 'list', 'headlines'];
export const SORT_KEYS: SortKey[] = ['newest', 'oldest', 'name', 'size'];

type Field = 'sort' | 'mode';
type Choices = { sort?: SortKey; mode?: ViewMode };

/** The choice made before per-folder views, kept as the default. */
function stored<T extends string>(key: string, allowed: readonly T[], fallback: T): T {
  const value = localStorage.getItem(key);
  return allowed.includes(value as T) ? (value as T) : fallback;
}

function descendants(node: FolderNode): FolderNode[] {
  return node.children.flatMap((child) => [child, ...descendants(child)]);
}

/** Only these reach the library index. */
function storable(id: string): boolean {
  if (id === ROOT_ID) return true;
  return library.find(id)?.zone === 'public';
}

class View {
  private readonly fallback = {
    mode: stored<ViewMode>('laniakea.view', VIEW_MODES, 'masonry'),
    sort: stored<SortKey>('laniakea.sort', SORT_KEYS, 'newest'),
  };
  own = $state<Record<string, Choices>>({});

  /** The open folder, then each folder above it, then the root. */
  private chain = $derived([...library.path.map((n) => n.id).reverse(), ROOT_ID]);

  mode = $derived(this.resolve('mode') as ViewMode);
  sort = $derived(this.resolve('sort') as SortKey);

  private resolve(field: Field): string {
    for (const id of this.chain) {
      const value = this.own[id]?.[field];
      if (value) return value;
    }
    return this.fallback[field];
  }

  async load(): Promise<void> {
    const list: FolderView[] = await api.listViews().catch(() => []);
    const own: Record<string, Choices> = {};
    for (const v of list) own[v.folderId] = { sort: v.sort ?? undefined, mode: v.mode ?? undefined };
    this.own = own;
  }

  setMode(mode: ViewMode): void {
    this.apply('mode', mode, false);
  }

  setSort(sort: SortKey): void {
    this.apply('sort', sort, false);
  }

  /**
   * Sets a choice on the open folder. With `below`, every folder under it
   * drops its own choice, so the whole subtree follows this one.
   */
  apply(field: Field, value: SortKey | ViewMode, below: boolean): void {
    const here = library.currentId;
    const changes: ViewChange[] = [{ folderId: here, field, value }];
    if (below) {
      const nodes = library.current
        ? descendants(library.current)
        : library.tree.flatMap((zone) => [zone, ...descendants(zone)]);
      for (const node of nodes) {
        if (this.own[node.id]?.[field]) changes.push({ folderId: node.id, field, value: null });
      }
    }
    const own = { ...this.own };
    for (const c of changes) own[c.folderId] = { ...own[c.folderId], [field]: c.value ?? undefined };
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
