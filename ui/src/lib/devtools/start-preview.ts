/**
 * DEVTOOL: puts the start screen back over the app, with Ctrl + Alt + A, and leaves its animation running until the same
 * keys take it away. It is the real one, not a copy: each time it is shown it arrives again from the beginning.
 */
import { motion } from '../motion/index.svelte';
import { DEVTOOLS } from './index';

let screen: HTMLElement | null = null;
let shown = false;

/** Installs the shortcut; safe to call more than once. Called while the start screen is still there, to keep hold of it. */
export function listenForStartPreview(): void {
  if (!DEVTOOLS || screen) return;
  screen = document.getElementById('start');
  if (!screen) return;
  window.addEventListener('keydown', (e) => {
    if (!(e.ctrlKey && e.altKey && !e.repeat && e.key.toLowerCase() === 'a')) return;
    e.preventDefault();
    if (shown) hide();
    else show();
  });
}

function show(): void {
  shown = true;
  screen!.classList.remove('leaving');
  document.body.append(screen!);
}

function hide(): void {
  shown = false;
  screen!.classList.add('leaving');
  setTimeout(() => {
    if (!shown) screen!.remove();
  }, motion.duration('view') + 50);
}
