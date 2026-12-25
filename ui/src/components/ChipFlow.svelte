<script lang="ts" generics="T">
  /**
   * A wrapping list of chips whose layout is worked out in code instead of by the browser's flow, so a change moves
   * every chip straight to where it ends up:
   *
   *  - each chip is measured once (and again if it resizes), and a pure function turns the widths, the width of the
   *    list, the gaps and the order into an x and y for every chip and a height for the list;
   *  - every chip sits at the top left of the list and is only ever moved by `transform`, and the list has an explicit
   *    height, so a change is just new targets and CSS transitions carry each chip from wherever it is;
   *  - a chip that arrives is placed at its final spot unseen and fades in; a chip that leaves stays where it was and
   *    fades out while its slot closes at once, and is dropped when it is gone.
   *
   * Nothing is measured from the live layout of the list, so scrolling, wrapping and reflow cannot disturb it, and no
   * animation is ever cancelled or restarted. "Ninguna" makes every transition instant, reduced motion keeps the
   * fades and drops the movement.
   */
  import { untrack, type Snippet } from 'svelte';
  import { SvelteMap, SvelteSet } from 'svelte/reactivity';
  import { motion } from '../lib/motion/index.svelte';

  let {
    items,
    key,
    chip,
    gap = 6,
    class: className = '',
  }: { items: T[]; key: (item: T) => string; chip: Snippet<[T]>; gap?: number; class?: string } = $props();

  type Ghost = { key: string; item: T };

  const sizes = new SvelteMap<string, { w: number; h: number }>();
  /** Chips that were just made: no transition until they have their place, and the new ones start unseen. */
  const settling = new SvelteSet<string>();
  /** Chips made together with the list itself appear at once. */
  const initial = new Set<string>();
  const made = new WeakSet<Element>();
  const lastPlace = new Map<string, { x: number; y: number }>();
  let width = $state(0);
  let ghosts = $state<Ghost[]>([]);
  let known = new Map<string, T>();
  let booted = false;
  const timers = new Set<ReturnType<typeof setTimeout>>();

  const keys = $derived(items.map(key));

  // A chip that is no longer in the list stays, as a ghost, until it has faded.
  $effect.pre(() => {
    const now = new Map(items.map((item) => [key(item), item]));
    const gone: Ghost[] = [];
    for (const [k, item] of known) if (!now.has(k) && !ghosts.some((g) => g.key === k)) gone.push({ key: k, item });
    const kept = ghosts.filter((g) => !now.has(g.key));
    if (gone.length > 0 || kept.length !== ghosts.length) ghosts = [...kept, ...gone];
    for (const g of gone) {
      const wait = motion.duration('micro');
      if (wait === 0) {
        ghosts = ghosts.filter((x) => x.key !== g.key);
        sizes.delete(g.key);
        continue;
      }
      const timer = setTimeout(() => {
        timers.delete(timer);
        ghosts = ghosts.filter((x) => x.key !== g.key);
        sizes.delete(g.key);
      }, wait + 40);
      timers.add(timer);
    }
    known = now;
  });

  /** The whole layout: where every live chip goes and how tall the list is. */
  const layout = $derived.by(() => {
    const at = new Map<string, { x: number; y: number }>();
    let x = 0;
    let y = 0;
    let rowHeight = 0;
    for (const k of keys) {
      const size = sizes.get(k);
      if (!size) continue;
      if (x > 0 && x + size.w > width) {
        x = 0;
        y += rowHeight + gap;
        rowHeight = 0;
      }
      at.set(k, { x, y });
      x += size.w + gap;
      rowHeight = Math.max(rowHeight, size.h);
    }
    return { at, height: rowHeight > 0 ? y + rowHeight : 0 };
  });

  /**
   * Chips that change row do not travel: they would cross the chips that are making room. They leave their old spot at
   * once, wait there unseen while the others glide, and fade in at their new one.
   */
  const hopping = new SvelteSet<string>();
  $effect.pre(() => {
    if (!motion.allowsMovement) return;
    for (const [k, p] of layout.at) {
      const was = lastPlace.get(k);
      if (!was || Math.abs(was.y - p.y) < 1 || hopping.has(k) || settling.has(k)) continue;
      hopping.add(k);
      const timer = setTimeout(() => {
        timers.delete(timer);
        hopping.delete(k);
      }, motion.duration('view') + 60);
      timers.add(timer);
    }
  });

  $effect(() => {
    for (const [k, p] of layout.at) lastPlace.set(k, p);
  });

  const rendered = $derived([
    ...items.map((item) => ({ item, k: key(item), leaving: false })),
    ...ghosts.map((g) => ({ item: g.item, k: g.key, leaving: true })),
  ]);

  function place(k: string, leaving: boolean): { x: number; y: number } {
    return (leaving ? lastPlace.get(k) : (layout.at.get(k) ?? lastPlace.get(k))) ?? { x: 0, y: 0 };
  }

  function track(list: HTMLElement): () => void {
    width = list.clientWidth;
    const watch = new ResizeObserver(() => (width = list.clientWidth));
    watch.observe(list);
    // The list counts as made once it has painted twice: what appears later is new.
    requestAnimationFrame(() => requestAnimationFrame(() => (booted = true)));
    return () => {
      watch.disconnect();
      for (const timer of timers) clearTimeout(timer);
    };
  }

  function measure(el: HTMLElement, k: string): () => void {
    const read = () => {
      const w = el.offsetWidth;
      const h = el.offsetHeight;
      const now = sizes.get(k);
      if (!now || now.w !== w || now.h !== h) sizes.set(k, { w, h });
    };
    read();
    // The attachment runs again whenever its chip's data does: only a chip made just now is new.
    if (!made.has(el)) {
      made.add(el);
      if (!booted) initial.add(k);
      settling.add(k);
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          settling.delete(k);
          initial.delete(k);
        }),
      );
    }
    const watch = new ResizeObserver(read);
    watch.observe(el);
    return () => watch.disconnect();
  }
</script>

<ul
  class={['flow', className]}
  style:height="{layout.height}px"
  style:--flow-move={motion.allowsMovement ? 'var(--m-view)' : '0ms'}
  {@attach track}
>
  {#each rendered as r (r.k)}
    {const p = $derived(place(r.k, r.leaving))}
    {const fresh = $derived(settling.has(r.k))}
    {const hop = $derived(hopping.has(r.k))}
    <li
      class={['item', { leaving: r.leaving, fresh, hop, hidden: !sizes.has(r.k) || (fresh && !initial.has(r.k)) }]}
      style:transform="translate({p.x}px, {p.y}px)"
      {@attach (el) => untrack(() => measure(el, r.k))}
    >
      {@render chip(r.item)}
    </li>
  {/each}
</ul>

<style>
  .flow {
    position: relative;
    margin: 0;
    padding: 0;
    list-style: none;
    transition: height var(--flow-move) cubic-bezier(0.33, 1, 0.68, 1);
  }
  .item {
    position: absolute;
    top: 0;
    left: 0;
    width: max-content;
    max-width: 100%;
    opacity: 1;
    transition:
      transform var(--flow-move) cubic-bezier(0.33, 1, 0.68, 1),
      opacity var(--m-micro) linear;
  }
  .item.fresh {
    transition: none;
  }
  .item.hop {
    transition: none;
    opacity: 0;
  }
  .item.hidden {
    opacity: 0;
  }
  .item.leaving {
    opacity: 0;
    pointer-events: none;
  }
</style>
