/** Multi-select over the items of the current view. */
import { SvelteSet } from 'svelte/reactivity';

class Selection {
  ids = new SvelteSet<string>();
  /** Row index used as the start of a Shift range. */
  anchor = $state<number | null>(null);
  size = $derived(this.ids.size);

  toggle(id: string, index: number): void {
    if (this.ids.has(id)) this.ids.delete(id);
    else this.ids.add(id);
    this.anchor = index;
  }

  /** Selects every id between the anchor and `index` (inclusive). */
  extendTo(index: number, idAt: (i: number) => string | undefined): void {
    const from = this.anchor ?? index;
    const [lo, hi] = from < index ? [from, index] : [index, from];
    for (let i = lo; i <= hi; i++) {
      const id = idAt(i);
      if (id) this.ids.add(id);
    }
  }

  replace(ids: Iterable<string>): void {
    this.ids.clear();
    for (const id of ids) this.ids.add(id);
  }

  /** Picks these ids, or drops them with `on` false; the others stay as they are. */
  setMany(ids: Iterable<string>, on: boolean): void {
    for (const id of ids) {
      if (on) this.ids.add(id);
      else this.ids.delete(id);
    }
  }

  clear(): void {
    this.ids.clear();
    this.anchor = null;
  }
}

export const selection = new Selection();
