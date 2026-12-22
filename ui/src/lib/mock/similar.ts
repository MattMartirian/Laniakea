/** Mirror of the core's typo hints (docs/tags.md), so the simulation behaves like the service. */

const fold = (text: string): string =>
  text
    .toLowerCase()
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '');

/** Optimal string alignment distance: inserts, deletes, substitutions and neighbour swaps. */
function distance(a: string, b: string): number {
  const rows: number[][] = Array.from({ length: a.length + 1 }, (_, i) => [i, ...Array(b.length).fill(0)]);
  for (let j = 0; j <= b.length; j++) rows[0][j] = j;
  for (let i = 1; i <= a.length; i++) {
    for (let j = 1; j <= b.length; j++) {
      const cost = a[i - 1] === b[j - 1] ? 0 : 1;
      let best = Math.min(rows[i - 1][j] + 1, rows[i][j - 1] + 1, rows[i - 1][j - 1] + cost);
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) best = Math.min(best, rows[i - 2][j - 2] + 1);
      rows[i][j] = best;
    }
  }
  return rows[a.length][b.length];
}

/** Names in `known` that look like a mistyped `name`: one edit from five letters, two from nine. */
export function similarTo(name: string, known: string[]): string[] {
  const wanted = fold(name.trim());
  const reach = wanted.length < 5 ? -1 : wanted.length < 9 ? 1 : 2;
  if (reach < 0) return [];
  return known.filter((t) => fold(t) !== wanted && distance(fold(t), wanted) <= reach);
}
