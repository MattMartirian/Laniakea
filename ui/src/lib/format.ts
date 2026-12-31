import { i18n } from './i18n/index.svelte';

const UNITS = ['B', 'KB', 'MB', 'GB', 'TB'];

/** In units of 1024, as the File Explorer counts them: a file has the same size here and there. */
export function formatSize(bytes: number): string {
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024;
    unit++;
  }
  const digits = unit === 0 || value >= 100 ? 0 : 1;
  return `${value.toLocaleString(i18n.locale, { maximumFractionDigits: digits })} ${UNITS[unit]}`;
}

export function formatDate(ms: number): string {
  return new Date(ms).toLocaleString(i18n.locale, { dateStyle: 'medium', timeStyle: 'short' });
}

/** 1:05 or 1:02:03, from milliseconds. */
export function formatDuration(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = String(total % 60).padStart(2, '0');
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`;
}

export function formatCount(n: number): string {
  return n.toLocaleString(i18n.locale);
}
