/** Where to start a followed file: at the point it was left, but not in its last seconds (then it starts over). */
export function startPoint(saved: number, length: number): number {
  if (!(saved > 0) || !Number.isFinite(length) || length <= 0) return 0;
  return saved >= length - 3 ? 0 : saved;
}
