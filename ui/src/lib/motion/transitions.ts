/**
 * Svelte transitions wrapped by the motion module. Svelte transitions are
 * interruptible by design (V-01): a new state change reverses or skips them.
 */
import { cubicOut } from 'svelte/easing';
import type { TransitionConfig } from 'svelte/transition';
import { motion } from './index.svelte';

type Kind = 'micro' | 'view';

export function mFade(_node: Element, { kind = 'micro' }: { kind?: Kind } = {}): TransitionConfig {
  return { duration: motion.duration(kind), easing: cubicOut, css: (t) => `opacity: ${t}` };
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
