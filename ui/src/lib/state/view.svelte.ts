/** How the item list is shown and ordered. Remembered between visits. */
import type { SortKey } from '../api/types';

export type ViewMode = 'masonry' | 'cards' | 'list' | 'headlines';

export const VIEW_MODES: ViewMode[] = ['masonry', 'cards', 'list', 'headlines'];
export const SORT_KEYS: SortKey[] = ['newest', 'oldest', 'name', 'size'];

const MODE_KEY = 'laniakea.view';
const SORT_KEY = 'laniakea.sort';

function stored<T extends string>(key: string, allowed: readonly T[], fallback: T): T {
  const value = localStorage.getItem(key);
  return allowed.includes(value as T) ? (value as T) : fallback;
}

class View {
  mode = $state<ViewMode>(stored(MODE_KEY, VIEW_MODES, 'masonry'));
  sort = $state<SortKey>(stored(SORT_KEY, SORT_KEYS, 'newest'));

  setMode(mode: ViewMode): void {
    this.mode = mode;
    localStorage.setItem(MODE_KEY, mode);
  }

  setSort(sort: SortKey): void {
    this.sort = sort;
    localStorage.setItem(SORT_KEY, sort);
  }

  /** List and headlines show folders as rows; the grid views show them in a strip. */
  get rows(): boolean {
    return this.mode === 'list' || this.mode === 'headlines';
  }
}

export const view = new View();
