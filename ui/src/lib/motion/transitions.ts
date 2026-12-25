/**
 * Svelte transitions wrapped by the motion module. Svelte transitions are
 * interruptible by design (V-01): a new state change reverses or skips them.
 */
import { flip } from 'svelte/animate';
import { cubicOut } from 'svelte/easing';
import type { TransitionConfig } from 'svelte/transition';
import { motion } from './index.svelte';

type Kind = 'micro' | 'view';

export function mFade(_node: Element, { kind = 'micro' }: { kind?: Kind } = {}): TransitionConfig {
  return { duration: motion.duration(kind), easing: cubicOut, css: (t) => `opacity: ${t}` };
}

/** A block growing from nothing to its height, so what is below it moves with it; a fade when movement is off. */
export function mCollapse(node: Element, { kind = 'view' }: { kind?: Kind } = {}): TransitionConfig {
  const el = node as HTMLElement;
  const style = getComputedStyle(el);
  const height = el.getBoundingClientRect().height;
  const top = parseFloat(style.paddingTop);
  const bottom = parseFloat(style.paddingBottom);
  const move = motion.allowsMovement;
  return {
    duration: motion.duration(kind),
    easing: cubicOut,
    css: (t) =>
      move
        ? `overflow: hidden; box-sizing: border-box; opacity: ${t}; height: ${t * height}px; padding-top: ${t * top}px; padding-bottom: ${t * bottom}px`
        : `opacity: ${t}`,
  };
}

/**
 * A block growing sideways from nothing to its width, so what sits beside it moves with it (the gap of the flex row it
 * is in is taken back too); a fade when movement is off.
 */
export function mExpand(node: Element, { kind = 'view' }: { kind?: Kind } = {}): TransitionConfig {
  const el = node as HTMLElement;
  const width = el.getBoundingClientRect().width;
  const gap = parseFloat(getComputedStyle(el.parentElement ?? el).columnGap) || 0;
  const move = motion.allowsMovement;
  return {
    duration: motion.duration(kind),
    easing: cubicOut,
    css: (t, u) =>
      move ? `overflow: hidden; opacity: ${t}; width: ${t * width}px; margin-right: ${-u * gap}px` : `opacity: ${t}`,
  };
}

/**
 * A side panel at the end of a row sliding out to the right (and back in from there). It keeps its own width, so its
 * text never reflows: the space it takes in the row is given back through a negative margin, and what is beside it
 * glides to its new size while the row clips the panel. Below the width where such a panel sits under the content
 * (760 px) there is no sideways room to give, and it only fades; so it does when movement is off.
 */
export function mSidePanel(node: Element, { kind = 'view' }: { kind?: Kind } = {}): TransitionConfig {
  if (!motion.allowsMovement || window.matchMedia('(max-width: 760px)').matches) return mFade(node, { kind });
  const el = node as HTMLElement;
  const row = el.parentElement;
  const width = el.getBoundingClientRect().width;
  return {
    duration: motion.duration(kind),
    easing: cubicOut,
    css: (_t, u) => `width: ${width}px; margin-right: ${-u * width}px; box-sizing: border-box`,
    // The row clips only while the panel moves.
    tick: (t) => {
      if (row) row.style.overflow = t > 0 && t < 1 ? 'hidden' : '';
    },
  };
}

/** A chip appearing: fades in and grows slightly from 92%; a plain fade when movement is off. */
export function mPop(_node: Element, { kind = 'micro' }: { kind?: Kind } = {}): TransitionConfig {
  const grow = motion.allowsMovement ? 0.08 : 0;
  return {
    duration: motion.duration(kind),
    easing: cubicOut,
    css: (t, u) => `opacity: ${t}; transform: scale(${1 - u * grow})`,
  };
}

/**
 * The siblings of a chip that came or went glide to their new place (FLIP: their final places are measured first, then
 * each one is moved from where it was). They hold their old places while the chip that leaves fades out, and only then
 * slide, so nothing is ever drawn on top of anything else. Use with `animate:` on the keyed child of an each block;
 * with movement off it jumps.
 */
export function mFlip(node: Element, rects: { from: DOMRect; to: DOMRect }, { kind = 'view' }: { kind?: Kind } = {}) {
  const move = motion.allowsMovement;
  return flip(node, rects, { delay: move ? motion.duration('micro') : 0, duration: move ? motion.duration(kind) : 0, easing: cubicOut });
}

/**
 * A chip leaving: it fades and shrinks a little, and at once stops taking room in its row (it is lifted out of the flow
 * where it was), so the chips after it glide into its place while it goes. The row needs `position: relative`.
 */
export function mLeave(node: Element, { kind = 'micro' }: { kind?: Kind } = {}): TransitionConfig {
  const el = node as HTMLElement;
  const { offsetLeft: left, offsetTop: top, offsetWidth: width } = el;
  const shrink = motion.allowsMovement ? 0.08 : 0;
  return {
    duration: motion.duration(kind),
    easing: cubicOut,
    css: (t, u) =>
      `position: absolute; left: ${left}px; top: ${top}px; width: ${width}px; margin: 0; opacity: ${t}; transform: scale(${1 - u * shrink})`,
  };
}

/** Small vertical offset plus fade; falls back to a plain fade when movement is off. */
export function mRise(
  _node: Element,
  { kind = 'micro', distance = 6 }: { kind?: Kind; distance?: number } = {},
): TransitionConfig {
  const move = motion.allowsMovement ? distance : 0;
  return {
    duration: motion.duration(kind),
    easing: cubicOut,
    css: (t, u) => `opacity: ${t}; transform: translateY(${u * move}px)`,
  };
}


/**
 * One part of a screen arriving in order: it waits for its turn (`index` steps of `gap` ms, after `lead` ms), then
 * fades in and rises a little. At "none" there is no wait and no motion.
 */
export function mStage(
  _node: Element,
  { index = 0, gap = 110, lead = 0, distance = 10 }: { index?: number; gap?: number; lead?: number; distance?: number } = {},
): TransitionConfig {
  const duration = motion.duration('view');
  const move = motion.allowsMovement ? distance : 0;
  return {
    duration,
    delay: duration > 0 ? lead + index * gap : 0,
    easing: cubicOut,
    css: (t, u) => `opacity: ${t}; transform: translateY(${u * move}px)`,
  };
}

/** Slides in from the right edge plus fade; a plain fade when movement is off. */
export function mSlide(
  _node: Element,
  { kind = 'view', distance = 24 }: { kind?: Kind; distance?: number } = {},
): TransitionConfig {
  const move = motion.allowsMovement ? distance : 0;
  return {
    duration: motion.duration(kind),
    easing: cubicOut,
    css: (t, u) => `opacity: ${t}; transform: translateX(${u * move}px)`,
  };
}

/**
 * A step of a flow arriving or leaving: it fades and drifts a few pixels along the direction of travel
 * (`dir` 1 forward, -1 back), a plain fade when movement is off.
 */
export function mStep(_node: Element, { dir = 1, leaving = false }: { dir?: number; leaving?: boolean } = {}): TransitionConfig {
  const drift = motion.allowsMovement ? 28 : 0;
  const sign = leaving ? -dir : dir;
  // The leaving step goes first and quickly; the arriving one waits for it, so the two never overlap.
  const out = Math.round(motion.duration('view') * 0.6);
  return {
    duration: leaving ? out : Math.round(motion.duration('view') * 1.1),
    delay: leaving ? 0 : out,
    easing: cubicOut,
    css: (t, u) => `opacity: ${t}; transform: translateX(${sign * u * drift}px)`,
  };
}
