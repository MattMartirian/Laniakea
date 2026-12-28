/**
 * The other half of the start screen (index.html and public/start.js): how long it stays, how it leaves, and the
 * colours the next one will have.
 */
import { motion } from './motion/index.svelte';

const COLORS_KEY = 'laniakea.start';
/** With a fast start it still finishes arriving: a mark that blinks and goes looks like a fault. */
const ARRIVES_MS = 900;

/** Resolves once the start screen has been on for long enough to be seen. */
export function startScreenSeen(): Promise<void> {
  const since = performance.getEntriesByName('start-seen').at(-1)?.startTime ?? performance.now();
  const left = motion.level === 'full' ? ARRIVES_MS - (performance.now() - since) : 0;
  return left > 0 ? new Promise((resolve) => setTimeout(resolve, left)) : Promise.resolve();
}

/** Fades it away over the app. */
export function leaveStartScreen(): void {
  const screen = document.getElementById('start');
  if (!screen || screen.classList.contains('leaving')) return;
  screen.classList.add('leaving');
  setTimeout(() => screen.remove(), motion.duration('view') + 50);
}

/** Keeps the theme's colours where the next start can read them before the themes themselves have loaded. */
export function rememberStartColors(background: string, accent: string, scheme: 'light' | 'dark'): void {
  localStorage.setItem(COLORS_KEY, JSON.stringify({ background, accent, scheme }));
  // The one of this page too, which the devtool may show again. Same values as public/start.js.
  const { style } = document.documentElement;
  style.setProperty('--start-bg', background);
  style.setProperty('--start-accent', accent);
  style.setProperty('--start-text', scheme === 'light' ? '#20242e' : '#e8eaf0');
}
