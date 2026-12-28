/**
 * DEVTOOL: the example galaxy, made of invented items, for trying out the galaxy
 * view without a real library (the sparkle button in the view bar). Deterministic.
 */
import type { Item, ItemKind } from '../api/types';

const WORDS = ['ember', 'orbit', 'fox', 'lantern', 'moss', 'cloud', 'stone', 'tide', 'window', 'meadow', 'copper', 'signal', 'quiet', 'harbor', 'knight', 'garden'];
const KINDS: ItemKind[] = ['image', 'image', 'image', 'image', 'video', 'audio', 'link', 'note'];

export function demoItems(count: number): Item[] {
  const out: Item[] = [];
  for (let i = 0; i < count; i++) {
    const a = WORDS[(i * 7) % WORDS.length];
    const b = WORDS[(i * 13 + 5) % WORDS.length];
    out.push({
      id: `demo-${i}`,
      folderId: 'zone-public',
      zone: 'public', sealed: false,
      title: `${a} ${b}`,
      name: `${a}-${b}`,
      kind: KINDS[i % KINDS.length],
      size: Math.round(2000 * Math.pow(10, 4 * (((i * 2654435761) >>> 0) / 4294967296))),
      modified: Date.now() - (((i * 40503) >>> 0) % 1000) * 0.73 * 86400000,
      tags: [],
      width: 4,
      height: 3,
    } as Item);
  }
  return out;
}
