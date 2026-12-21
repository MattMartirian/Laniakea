/**
 * How the item list is shown and ordered, chosen per folder. A folder without
 * its own choice uses the nearest folder above it whose choice was applied
 * to all its subfolders, then the defaults. Choices for the root and Public folders are stored with the
 * library; choices inside protected zones last for this window only, so the
 * unencrypted index never names their folders.
 */
import { api } from '../api';
import type { FolderNode, FolderPlacement, FolderView, SortKey, ViewChange, ViewMode } from '../api/types';
import { library, ROOT_ID } from './library.svelte';

export type { FolderPlacement, ViewMode };

export const VIEW_MODES: ViewMode[] = ['masonry', 'cards', 'list', 'headlines'];
export const SORT_KEYS: SortKey[] = ['newest', 'oldest', 'name', 'size'];

export type Field = 'sort' | 'mode' | 'folders';
type Choices = {
  sort?: SortKey;
  sortBelow?: boolean;
  mode?: ViewMode;
  modeBelow?: boolean;
  folders?: FolderPlacement;
  foldersBelow?: boolean;
};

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
    folders: 'first' as FolderPlacement,
  };
  own = $state<Record<string, Choices>>({});

  /** The open folder, then each folder above it, then the root. */
  private chain = $derived([...library.path.map((n) => n.id).reverse(), ROOT_ID]);

  mode = $derived(this.resolve('mode') as ViewMode);
  sort = $derived(this.resolve('sort') as SortKey);
  folders = $derived(this.resolve('folders') as FolderPlacement);
  /** Where folders go when they are shown again. */
  private lastPlacement: FolderPlacement = 'first';

  private resolve(field: Field): string {
    const [here, ...above] = this.chain;
    const own = here ? this.own[here]?.[field] : undefined;
    if (own) return own;
    for (const id of above) {
      const choice = this.own[id];
      if (choice?.[field] && choice[`${field}Below`]) return choice[field];
    }
    return this.fallback[field];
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
      };
    }
    this.own = own;
  }

  setMode(mode: ViewMode): void {
    this.apply('mode', mode, false);
  }

  setSort(sort: SortKey): void {
    this.apply('sort', sort, false);
  }

  setFolders(placement: FolderPlacement): void {
    this.apply('folders', placement, false);
  }

  toggleFolders(): void {
    if (this.folders !== 'none') this.lastPlacement = this.folders;
    this.setFolders(this.folders === 'none' ? this.lastPlacement : 'none');
  }

  /**
   * Sets a choice on the open folder only. With `below`, it also holds for
   * every folder under it: those drop their own choice and follow this one,
   * and so will subfolders made later.
   */
  apply(field: Field, value: SortKey | ViewMode | FolderPlacement, below: boolean): void {
    const here = library.currentId;
    const changes: ViewChange[] = [{ folderId: here, field, value, below }];
    if (below) {
      const nodes = library.current
        ? descendants(library.current)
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
