/** Contract shared by every item view so ItemList can drive them the same way. */
import type { Item } from '../../lib/api/types';
import type { RowData } from '../ItemRow.svelte';

export type NavKey = 'ArrowUp' | 'ArrowDown' | 'ArrowLeft' | 'ArrowRight' | 'PageUp' | 'PageDown';

export interface ViewProps {
  count: number;
  /** Entry at an index: folder rows (list views only), items, or not loaded yet. */
  entry: (index: number) => RowData;
  active: number;
  isSelected: (index: number) => boolean;
  onRange: (start: number, end: number) => void;
  onEntryClick: (event: MouseEvent, index: number) => void;
  onOpen: (index: number) => void;
  onToggle: (index: number) => void;
  onMenu: (index: number, anchor: HTMLElement) => void;
  onEntryContext: (event: MouseEvent, index: number) => void;
}

/** Methods each view exports for keyboard navigation. */
export interface ViewApi {
  ensureVisible(index: number): void;
  step(index: number, key: NavKey): number;
}

export function itemOf(data: RowData): Item | undefined {
  return data.type === 'item' ? data.item : undefined;
}
