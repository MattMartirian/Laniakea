/** Keeps the list in step with what is asked of it: folder, filters, order, view and page size. */
import { untrack } from 'svelte';
import { api } from '../api';
import type { Item } from '../api/types';
import { motion } from '../motion/index.svelte';
import { library } from '../state/library.svelte';
import { selection } from '../state/selection.svelte';
import { thumbLog } from '../state/thumblog.svelte';
import { view } from '../state/view.svelte';
import type { ListMotion } from './motion.svelte';
import { PAGE, type ListModel } from './model.svelte';

/** Call once while the list component is being set up: the effects live as long as it does. */
export function followQuery(list: ListModel, moves: ListMotion): void {
  /** The folder the list on screen belongs to. */
  let arrivedIn = '';

  // Another view or another page size is another list of pages: back to the first.
  $effect(() => {
    void list.mode;
    void list.pageSize;
    untrack(() => (list.pageNo = 0));
  });

  // Reload from scratch when the folder, filters, sort or lock state change.
  $effect(() => {
    const q = list.query;
    void library.version;
    if (list.locked) return;
    untrack(() => {
      const gen = list.restart();
      // Where the cards were, so the ones that stay glide to their new place instead of jumping (a search, a sort).
      // A different folder has nothing to glide from: its cards arrive one after another.
      const sameFolder = list.ready && arrivedIn === q.folderId;
      thumbLog.add('RELOAD', { gen, sameFolder, folder: q.folderId.slice(0, 8), text: q.text.length, tags: q.tags.length, sort: q.sort, hidden: q.hiddenKinds?.length ?? 0 });
      moves.expect(sameFolder && motion.duration('view') > 0 ? moves.snapshot() : null);
      arrivedIn = q.folderId;
      // In the same folder the cards on screen stay where they are until the new list arrives, so they are not torn
      // down and rebuilt (which would reload their thumbnails); another folder starts from an empty list.
      if (!sameFolder) {
        list.ready = false;
        list.loaded = [];
        list.shapes = new Float32Array(0);
        list.total = 0;
      }
      list.active = 0;
      selection.clear();
      list.scroller?.scrollTo(0, 0);
      // A tag edit reloads the same list: the page stays. A new folder, search or order starts at the first one.
      const key = JSON.stringify(q);
      if (key !== list.pageKey) list.pageNo = 0;
      list.pageKey = key;
      // Masonry needs the shapes of the new list too; in the same folder they come together with it.
      const withShapes = sameFolder && list.mode === 'masonry';
      Promise.all([api.listItems(q, 0, PAGE), withShapes ? api.listShapes(q) : Promise.resolve(null)]).then(
        ([page, newShapes]) => {
          if (gen !== list.generation) return;
          const items: (Item | undefined)[] = new Array(page.total);
          page.items.forEach((item, i) => (items[i] = item));
          thumbLog.add('arrived', { gen, total: page.total, first: page.items.slice(0, 4).map((i) => i.id.slice(0, 6)) });
          list.loaded = items;
          list.total = page.total;
          if (newShapes) list.shapes = newShapes;
          list.ready = true;
          list.reloading = false;
          // The window kept moving while the list was on its way: ask for the pages it shows now.
          list.onRange(list.seen.start, list.seen.end);
          if (list.mode !== 'masonry' || newShapes) void moves.playArrival();
        },
        () => {
          if (gen !== list.generation) return;
          list.ready = true;
          list.reloading = false;
        },
      );
    });
  });

  // Where the subfolders sit among the items, for a view whose folders the user placed by hand.
  $effect(() => {
    const viewId = library.currentId;
    void library.version;
    const deep = view.subitems === 'on';
    if (!list.among || list.locked || library.current === undefined || library.filtering) return;
    api.folderSlots(viewId, deep).then(
      (s) => viewId === untrack(() => library.currentId) && (list.slots = s),
      () => (list.slots = []),
    );
  });

  // Masonry needs every item's shape before it can place cards.
  $effect(() => {
    if (list.mode !== 'masonry' || !list.ready || list.locked) return;
    const gen = list.generation;
    const q = untrack(() => list.query);
    api.listShapes(q).then((s) => {
      if (gen !== list.generation) return;
      list.shapes = s;
      void moves.playArrival();
    });
  });
}
