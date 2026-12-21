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
 * A handful of files should look like a small cluster, not a thin spiral:
 * scattered inside a soft ball, then pushed apart until none sits on another.
 * The same ids always give the same cluster.
 */
export function clusterStars(ids: string[]): Star[] {
  const n = ids.length;
  const pts = ids.map((id) => {
    const rnd = randoms(id);
    return { x: gauss(rnd) * 1.2, y: gauss(rnd) * 0.9, z: gauss(rnd) * 1.2 };
  });
  const wish = 0.9 / Math.cbrt(Math.max(1, n));
  for (let pass = 0; pass < 60; pass++) {
    for (let i = 0; i < n; i++) {
      let fx = -pts[i].x * 0.02;
      let fy = -pts[i].y * 0.02;
      let fz = -pts[i].z * 0.02;
      for (let j = 0; j < n; j++) {
        if (i === j) continue;
        const dx = pts[i].x - pts[j].x;
        const dy = pts[i].y - pts[j].y;
        const dz = pts[i].z - pts[j].z;
        const d = Math.hypot(dx, dy, dz) || 0.001;
        if (d < wish) {
          const push = ((wish - d) / d) * 0.25;
          fx += dx * push;
          fy += dy * push;
          fz += dz * push;
        }
      }
      pts[i].x += fx;
      pts[i].y += fy;
      pts[i].z += fz;
    }
  }
  const reach = Math.max(0.001, ...pts.map((p) => Math.hypot(p.x, p.y, p.z)));
  return pts.map((p) => ({ x: (p.x / reach) * 0.9, y: (p.y / reach) * 0.9, z: (p.z / reach) * 0.9, radius: Math.hypot(p.x, p.z) / reach }));
}
