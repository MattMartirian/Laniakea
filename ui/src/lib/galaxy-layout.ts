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

export function starFor(id: string): Star {
  const rnd = randoms(id);
  // A fifth of the stars form the round bulge at the heart of the galaxy.
  if (rnd() < 0.2) {
    const r = Math.pow(rnd(), 1.6) * 0.3;
    const a = rnd() * Math.PI * 2;
    return { x: Math.cos(a) * r, y: (rnd() - 0.5) * 0.12, z: Math.sin(a) * r, radius: r };
  }
  const arm = Math.floor(rnd() * ARMS);
  // Denser towards the middle, thinning out towards the rim.
  const radius = 0.08 + 0.92 * Math.pow(rnd(), 1.2);
  const scatter = (rnd() + rnd() + rnd() - 1.5) * (0.3 + radius * 0.25);
  const theta = (arm / ARMS) * Math.PI * 2 + radius * 3.4 + scatter;
  const thickness = (rnd() + rnd() - 1) * 0.1 * (1 - radius * 0.7);
  return { x: Math.cos(theta) * radius, y: thickness, z: Math.sin(theta) * radius, radius };
}
