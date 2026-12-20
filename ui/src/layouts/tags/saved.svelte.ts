/**
 * Saved searches for the tags-first layout. Memory only for now: a saved
 * search names folders and tags, so on disk it must live encrypted inside
 * its zone, which needs the real service.
 */
import type { TagFilter } from '../../lib/api/types';
import { library } from '../../lib/state/library.svelte';

export interface SavedSearch {
  id: number;
  name: string;
  folderId: string;
  text: string;
  tags: TagFilter[];
}

function nameOf(text: string, tags: TagFilter[]): string {
  const parts = tags.map((f) => (f.exclude ? `-${f.tag}` : f.tag));
  if (text.trim()) parts.push(`“${text.trim()}”`);
  return parts.join(' ');
}

class Saved {
  list = $state<SavedSearch[]>([]);
  private next = 1;

  saveCurrent(): void {
    const tags = library.tags.map((f) => ({ ...f }));
    const name = nameOf(library.text, tags);
    if (!name || this.list.some((s) => s.name === name && s.folderId === library.currentId)) return;
    this.list = [
      ...this.list,
      { id: this.next++, name, folderId: library.currentId, text: library.text, tags },
    ];
  }

  apply(search: SavedSearch): void {
    library.navigate(search.folderId);
    library.text = search.text;
    library.tags = search.tags.map((f) => ({ ...f }));
  }

  remove(id: number): void {
    this.list = this.list.filter((s) => s.id !== id);
  }
}

export const saved = new Saved();
