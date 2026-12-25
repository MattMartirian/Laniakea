/**
 * A short log of what happens to thumbnails, for finding out why one stays empty. Off by default (Settings, under
 * Images). It keeps the last few hundred lines in memory only, so it costs nothing while off and leaves nothing on
 * disk. A line holds the first characters of an id, the kind and the extension, never a name, a path or a title.
 */
const KEY = 'laniakea.thumbLog';
const LIMIT = 800;

class ThumbLog {
  on = $state(localStorage.getItem(KEY) === 'on');
  /** Lines kept, shown to the Settings page as a count. */
  count = $state(0);
  private lines: string[] = [];
  private start = performance.now();

  setOn(on: boolean): void {
    this.on = on;
    localStorage.setItem(KEY, on ? 'on' : 'off');
    if (on) this.add('log', { started: new Date().toISOString(), agent: navigator.userAgent.slice(0, 80) });
  }

  /** One line: milliseconds since the page opened, the event, then `key=value` pairs. */
  add(event: string, fields: Record<string, unknown> = {}): void {
    if (!this.on) return;
    const pairs = Object.entries(fields).map(([k, v]) => `${k}=${typeof v === 'string' ? v : JSON.stringify(v)}`);
    this.lines.push(`${String(Math.round(performance.now() - this.start)).padStart(7)} ${event.padEnd(10)} ${pairs.join(' ')}`);
    if (this.lines.length > LIMIT) this.lines.splice(0, this.lines.length - LIMIT);
    this.count = this.lines.length;
  }

  text(): string {
    return this.lines.join('\n');
  }

  clear(): void {
    this.lines = [];
    this.count = 0;
  }
}

export const thumbLog = new ThumbLog();

/** How a card's file is named in the log: no name, only the start of the id, the kind and the extension. */
export function who(item: { id: string; kind: string; name: string }): string {
  return `${item.id.slice(0, 6)}/${item.kind}/${item.name.split('.').pop()?.toLowerCase().slice(0, 5) ?? ''}`;
}

/** What the browser recorded for a request of `src`: the status, bytes and time, or that it never made one. */
export function timing(src: string | null | undefined): string {
  if (!src) return 'none';
  const found = performance.getEntriesByName(new URL(src, location.href).href).at(-1) as PerformanceResourceTiming | undefined;
  if (!found) return 'no-request';
  return `status=${found.responseStatus} bytes=${found.transferSize} ms=${Math.round(found.duration)} at=${Math.round(found.startTime)}`;
}
