/**
 * Fades the whole app from one theme to another instead of snapping. Every theme colour is blended in OKLCH (see
 * color-lerp.ts) by a requestAnimationFrame loop, and written as an inline custom property on the root element.
 * Switching again in the middle does not restart from the base theme: the new fade starts from the colours on
 * screen at that moment, and its 0.4 s clock starts over (so two nearly equal themes just fade slowly, by design).
 * When a fade ends the inline values are removed, so the final colours are exactly the theme's own tokens.
 */
import { easeInOut, hexToOklch, lerpOklch, oklchToHex, type Oklch } from './color-lerp';
import { THEME_VARS as VARS } from './theme-vars';
import { motion } from './motion/index.svelte';
import { applyTheme, type Theme } from './themes';

export const FADE_MS = 400;

interface Channel {
  name: string;
  from: Oklch;
  to: Oklch;
  /** The last hex written, so a frame only touches the variables whose colour really changed. */
  last: string;
}

let frame = 0;
/** The colours on screen now, as OKLCH, while a fade runs. Null when the page shows a plain theme. */
let shown: Map<string, Oklch> | null = null;

const root = (): HTMLElement => document.documentElement;
const read = (name: string): string => getComputedStyle(root()).getPropertyValue(`--${name}`).trim();

function stop(): void {
  if (frame) cancelAnimationFrame(frame);
  frame = 0;
}

/**
 * While colours are being blended by hand, the CSS colour transitions are switched off (see base.css): each frame
 * changes every variable, and a transition on top would start a new 160 ms slide on every element every frame,
 * which costs a lot and makes colours trail behind the blend.
 */
function setBlending(on: boolean): void {
  root().classList.toggle('theme-blending', on);
}

function clearInline(): void {
  for (const name of VARS) root().style.removeProperty(`--${name}`);
}

/** Puts a theme on the page, fading from whatever is on screen over `ms`. Reduced motion or none switches at once. */
export function fadeToTheme(theme: Theme, ms: number = FADE_MS): void {
  if (root().dataset.theme === theme && !frame) return;
  const blend = motion.level === 'full' && ms > 0 && typeof requestAnimationFrame !== 'undefined';
  setBlending(blend);
  if (motion.level !== 'full' || ms <= 0 || typeof requestAnimationFrame === 'undefined') {
    stop();
    shown = null;
    clearInline();
    applyTheme(theme);
    return;
  }

  // What the page shows now: the running fade's colours, or the current theme's own.
  const start = new Map<string, Oklch>();
  for (const name of VARS) {
    const c = shown?.get(name) ?? hexToOklch(read(name));
    if (c) start.set(name, c);
  }
  stop();
  clearInline();
  applyTheme(theme);

  // Read every target first and write afterwards: a read after a write makes the browser restyle the whole page
  // again, and with thirty variables that alternation cost 40 to 70 ms before the first frame.
  const targets = new Map<string, Oklch | null>();
  for (const name of VARS) targets.set(name, hexToOklch(read(name)));
  const channels: Channel[] = [];
  for (const name of VARS) {
    const from = start.get(name);
    const to = targets.get(name);
    if (!from || !to) continue; // not a plain #rrggbb: it takes the new theme at once
    if (from.l === to.l && from.c === to.c && from.h === to.h) continue;
    channels.push({ name, from, to, last: oklchToHex(from) });
  }
  for (const ch of channels) root().style.setProperty(`--${ch.name}`, ch.last);
  if (channels.length === 0) {
    shown = null;
    setBlending(false);
    return;
  }
  shown = new Map(start);

  const t0 = performance.now();
  const step = (now: number): void => {
    const t = Math.min(1, (now - t0) / ms);
    if (t >= 1) {
      frame = 0;
      shown = null;
      clearInline(); // the theme's own tokens, to the last digit
      setBlending(false);
      return;
    }
    const eased = easeInOut(t);
    for (const ch of channels) {
      const c = lerpOklch(ch.from, ch.to, eased);
      shown!.set(ch.name, c);
      const hex = oklchToHex(c);
      if (hex !== ch.last) {
        ch.last = hex;
        root().style.setProperty(`--${ch.name}`, hex);
      }
    }
    frame = requestAnimationFrame(step);
  };
  frame = requestAnimationFrame(step);
}
