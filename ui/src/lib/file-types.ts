/**
 * The kinds of file the top bar can show or hide. One list drives the filter button, the menu, the saved choice
 * and the query sent to the service: a new kind (PDFs, say) is one more entry here, plus its name in the language
 * files and a matching rule in the service's `hidden_kinds`.
 */
import type { IconName } from '../components/Icon.svelte';

export interface FileTypeDef {
  /** What the service is asked to leave out (`hiddenKinds`). */
  id: string;
  icon: IconName;
}

export const FILE_TYPES: readonly FileTypeDef[] = [
  { id: 'image', icon: 'image' },
  { id: 'gif', icon: 'gif' },
  { id: 'video', icon: 'video' },
  { id: 'audio', icon: 'audio' },
  { id: 'file', icon: 'file' },
];

const KNOWN = new Set(FILE_TYPES.map((d) => d.id));

/** The hidden kinds from what was saved: only known ids, each once, in the order of the list. */
export function parseHidden(saved: string | null): string[] {
  let listed: unknown;
  try {
    listed = saved ? JSON.parse(saved) : [];
  } catch {
    return [];
  }
  const ids = new Set(Array.isArray(listed) ? listed.filter((x): x is string => typeof x === 'string') : []);
  return FILE_TYPES.filter((d) => ids.has(d.id) && KNOWN.has(d.id)).map((d) => d.id);
}

/** The hidden kinds after hiding or showing `id`, in the order of the list. Hiding every kind is allowed: the view is then empty. */
export function withHidden(hidden: readonly string[], id: string, hide: boolean): string[] {
  if (!KNOWN.has(id)) return [...hidden];
  const rest = hidden.filter((x) => x !== id);
  return FILE_TYPES.filter((d) => d.id === id ? hide : rest.includes(d.id)).map((d) => d.id);
}
