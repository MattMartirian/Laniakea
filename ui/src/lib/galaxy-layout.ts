/**
 * Where each star of the galaxy view sits. Positions come from the item's id
 * alone, so a file keeps its place between visits and no layout is stored.
 */

export interface Star {
  x: number;
  y: number;
  z: number;
  /** 0 (centre) to 1 (rim). */
  radius: number;
  /** The star at the heart of a small cluster. */
  core?: boolean;
}

/** A fast string hash (FNV-1a) turned into a sequence of numbers in [0, 1). */
function randoms(id: string): () => number {
  let h = 2166136261;
  for (let i = 0; i < id.length; i++) h = Math.imul(h ^ id.charCodeAt(i), 16777619);
  return () => {
    h = Math.imul(h ^ (h >>> 15), 2246822507);
    h = Math.imul(h ^ (h >>> 13), 3266489909);
    h ^= h >>> 16;
    return (h >>> 0) / 4294967296;
  };
}

const ARMS = 3;

const gauss = (rnd: () => number) => rnd() + rnd() + rnd() - 1.5;

export function starFor(id: string): Star {
  const rnd = randoms(id);
  // A fifth of the stars form the round bulge at the heart of the galaxy, thick and fuzzy.
  if (rnd() < 0.2) {
    const r = Math.pow(rnd(), 1.5) * 0.34;
    const a = rnd() * Math.PI * 2;
    return { x: Math.cos(a) * r, y: gauss(rnd) * 0.22 * (1 - r), z: Math.sin(a) * r, radius: r };
  }
  const arm = Math.floor(rnd() * ARMS);
  // Packed towards the middle, thinning out towards the rim.
  const radius = 0.08 + 0.92 * Math.pow(rnd(), 1.45);
  // Arms that wander: each bends and swells in its own way, and some stars are stray spurs.
  const wobble = Math.sin(radius * 6.5 + arm * 2.1) * 0.22 + Math.sin(radius * 13 + arm * 5) * 0.08;
  const spur = rnd() < 0.12 ? (rnd() - 0.5) * 0.9 : 0;
  const scatter = gauss(rnd) * (0.3 + radius * 0.3);
  const theta = (arm / ARMS) * Math.PI * 2 + radius * 3.4 + wobble + scatter + spur;
  // Thick near the centre and flaring at random along the arms.
  const flare = 0.05 + 0.2 * Math.exp(-radius * 2.4) + (rnd() < 0.1 ? 0.12 : 0);
  return { x: Math.cos(theta) * radius, y: gauss(rnd) * flare, z: Math.sin(theta) * radius, radius };
}

/**
 * A handful of files should look like a small cluster: one file at the heart
 * and the rest around it in loose shells, spread evenly over a flattened ball
 * but never in a regular pattern. The same ids always give the same cluster,
 * and the file with the lowest hash is the one in the middle.
 */
export function clusterStars(ids: string[]): Star[] {
  const order = ids
    .map((id, index) => ({ index, rnd: randoms(id) }))
    .map((e) => ({ ...e, key: e.rnd() }))
    .sort((a, b) => a.key - b.key);
  const out: Star[] = new Array(ids.length);
  const others = order.length - 1;
  order.forEach((entry, rank) => {
    if (rank === 0) {
      out[entry.index] = { x: 0, y: 0, z: 0, radius: 0, core: true };
      return;
    }
    const i = rank - 1;
    const rnd = entry.rnd;
    // Even directions over a sphere (golden angle), nudged so they do not look laid out.
    const up = 1 - (2 * (i + 0.5)) / others;
    const ring = Math.sqrt(Math.max(0, 1 - up * up));
    const turn = i * 2.399963 + (rnd() - 0.5) * 0.7;
    const jitter = (rnd() - 0.5) * 0.25;
    // Nearer the middle more often than the edge, in no particular order.
    const shell = 0.3 + 0.62 * Math.pow((i * 0.618034 + rnd() * 0.35) % 1, 0.8);
    out[entry.index] = {
      x: Math.cos(turn) * ring * shell,
      y: (up + jitter) * shell * 0.7,
      z: Math.sin(turn) * ring * shell,
      radius: shell,
    };
  });
  return out;
}
