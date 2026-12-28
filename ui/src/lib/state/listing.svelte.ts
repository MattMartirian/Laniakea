/**
 * What the item list is showing right now, so any layout can place the
 * count, the focused item or a viewer wherever its design wants them.
 * ItemList is the only writer.
 */
import type { Item } from '../api/types';

/** Random access to the loaded items, for viewers that step through them. */
export interface ItemSource {
  count: number;
  at(index: number): Item | undefined;
  /** Asks the list to load the page holding this index. */
  load(index: number): void;
  /** Where an item is in the list as it is now, or -1. */
  find(id: string): Promise<number>;
}

class Listing {
  total = $state(0);
  ready = $state(false);
  /** Item under the keyboard cursor or last clicked; drives detail panels. */
  focused = $state.raw<Item | null>(null);
  /** Index of the focused item among items (folders not counted), or -1. */
  focusedIndex = $state(-1);
  source = $state.raw<ItemSource | null>(null);
}

export const listing = new Listing();
