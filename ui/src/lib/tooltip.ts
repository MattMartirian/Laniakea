/**
 * A small tooltip for buttons that show only an icon: `use:tooltip={'Name'}` (or `{@attach}` with the same
 * function). It appears a moment after the pointer rests on the element or the keyboard focuses it, above it or
 * below when there is no room, and goes away on leaving, blurring, pressing or Escape. The element keeps its own
 * aria-label; this is only the visible hint.
 */
import { motion } from './motion/index.svelte';

const DELAY_MS = 200;

let tip: HTMLDivElement | null = null;

function hide(): void {
  tip?.remove();
  tip = null;
}

function show(node: HTMLElement, text: string): void {
  hide();
  const el = document.createElement('div');
  el.className = 'tip';
  el.setAttribute('role', 'presentation');
  el.textContent = text;
  document.body.append(el);
  const box = node.getBoundingClientRect();
  const own = el.getBoundingClientRect();
  const above = box.top - own.height - 8 >= 4;
  const left = Math.min(Math.max(4, box.left + box.width / 2 - own.width / 2), window.innerWidth - own.width - 4);
  el.style.left = `${left}px`;
  el.style.top = `${above ? box.top - own.height - 8 : box.bottom + 8}px`;
  const move = motion.allowsMovement ? (above ? 4 : -4) : 0;
  el.animate(
    [
      { opacity: 0, transform: `translateY(${move}px)` },
      { opacity: 1, transform: 'translateY(0)' },
    ],
    { duration: motion.duration('micro'), easing: 'ease-out' },
  );
  tip = el;
}

export function tooltip(node: HTMLElement, text: string): { update(next: string): void; destroy(): void } {
  let label = text;
  let timer = 0;
  const arm = () => {
    clearTimeout(timer);
    timer = window.setTimeout(() => show(node, label), DELAY_MS);
  };
  const off = () => {
    clearTimeout(timer);
    hide();
  };
  const focus = () => {
    // Only for the keyboard: a click focuses too, and the tip would flash under the pointer.
    if (node.matches(':focus-visible')) arm();
  };
  const key = (event: KeyboardEvent) => {
    if (event.key === 'Escape') off();
  };
  node.addEventListener('pointerenter', arm);
  node.addEventListener('pointerleave', off);
  node.addEventListener('pointerdown', off);
  node.addEventListener('focus', focus);
  node.addEventListener('blur', off);
  node.addEventListener('keydown', key);
  return {
    update(next) {
      label = next;
    },
    destroy() {
      off();
      node.removeEventListener('pointerenter', arm);
      node.removeEventListener('pointerleave', off);
      node.removeEventListener('pointerdown', off);
      node.removeEventListener('focus', focus);
      node.removeEventListener('blur', off);
      node.removeEventListener('keydown', key);
    },
  };
}
