/** Generates stable fake items for a folder. */
import type { Item, ItemKind, ZoneKind } from '../api/types';
import { SOURCES, TAG_POOL, TITLE_WORDS } from './fixtures';
import { hashString, pick, seeded } from './random';

interface KindSpec {
  kind: ItemKind;
  weight: number;
  ext: string;
  size: [number, number];
  /** Aspect ratios (width, height) the preview can have. */
  shapes: [number, number][];
}

const PHOTO_SHAPES: [number, number][] = [
  [1, 1], [4, 5], [3, 4], [2, 3], [3, 2], [16, 9], [9, 16], [21, 9],
];

const KINDS: KindSpec[] = [
  { kind: 'image', weight: 70, ext: 'png', size: [200_000, 4_000_000], shapes: PHOTO_SHAPES },
  { kind: 'video', weight: 10, ext: 'mp4', size: [5_000_000, 900_000_000], shapes: [[16, 9], [9, 16]] },
  { kind: 'audio', weight: 5, ext: 'mp3', size: [2_000_000, 12_000_000], shapes: [[1, 1]] },
  { kind: 'link', weight: 7, ext: 'url', size: [200, 2_000], shapes: [[40, 21]] },
  { kind: 'note', weight: 5, ext: 'md', size: [500, 40_000], shapes: [[4, 3]] },
  { kind: 'pdf', weight: 3, ext: 'pdf', size: [80_000, 30_000_000], shapes: [[3, 4]] },
];
const TOTAL_WEIGHT = KINDS.reduce((sum, k) => sum + k.weight, 0);
const NEWEST = Date.UTC(2026, 11, 8, 10, 20);
const DAY = 86_400_000;
const BASE_PX = 1200;

function folderTag(folderName: string): string {
  return folderName.toLowerCase().replace(/\s+/g, '_');
}

function makeTitle(rand: () => number): string {
  const count = 2 + Math.floor(rand() * 2);
  const words = Array.from({ length: count }, () => pick(rand, TITLE_WORDS));
  const text = words.join(' ');
  return text.charAt(0).toUpperCase() + text.slice(1);
}

export function generateItems(folderId: string, folderName: string, zone: ZoneKind, count: number): Item[] {
  const items: Item[] = new Array(count);
  const ownTag = folderTag(folderName);
  const base = hashString(folderId);
  for (let i = 0; i < count; i++) {
    const rand = seeded(base + i * 7919);
    let roll = rand() * TOTAL_WEIGHT;
    const spec = KINDS.find((k) => (roll -= k.weight) < 0) ?? KINDS[0];
    const [w, h] = pick(rand, spec.shapes);
    const tags = new Set<string>([ownTag]);
    const extra = 1 + Math.floor(rand() * 4);
    for (let n = 0; n < extra; n++) tags.add(pick(rand, TAG_POOL));
    const title = makeTitle(rand);
    const slug = title.toLowerCase().replace(/\s+/g, '_');
    items[i] = {
      id: `${folderId}.${i.toString(36)}`,
      folderId,
      zone,
      sealed: zone !== 'public',
      title,
      // Every third picture is a GIF, so the animated-image paths have something to open.
      name: `${slug}_${String(i + 1).padStart(5, '0')}.${spec.kind === 'image' && i % 3 === 0 ? 'gif' : spec.ext}`,
      kind: spec.kind,
      size: Math.round(spec.size[0] + rand() * (spec.size[1] - spec.size[0])),
      modified: NEWEST - Math.floor(rand() * 400) * DAY - Math.floor(rand() * DAY),
      tags: [...tags].sort(),
      width: BASE_PX,
      height: Math.round((BASE_PX * h) / w),
      source: spec.kind === 'link' ? pick(rand, SOURCES) : undefined,
    };
  }
  return items;
}
