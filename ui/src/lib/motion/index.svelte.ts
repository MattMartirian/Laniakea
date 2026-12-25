/**
 * Motion module (GDD P3, V-04, INV-V1): the single control point for every
 * animation in the UI. Components never hardcode durations: CSS reads the
 * --m-* variables set here, and Svelte transitions go through ./transitions.
 */

export type MotionPreference = 'system' | 'full' | 'reduced' | 'none';
export type MotionLevel = Exclude<MotionPreference, 'system'>;

const STORAGE_KEY = 'laniakea.motion';

/** Durations in ms for the "full" level (V-02). */
const FULL = { micro: 160, view: 260, unlock: 350 } as const;
/** "Reduced" keeps short fades and drops movement. */
const REDUCED = { micro: 90, view: 120, unlock: 120 } as const;

const reduceQuery =
  typeof window !== 'undefined' ? window.matchMedia('(prefers-reduced-motion: reduce)') : null;

function readStored(): MotionPreference {
  const value = typeof localStorage !== 'undefined' ? localStorage.getItem(STORAGE_KEY) : null;
  return value === 'full' || value === 'reduced' || value === 'none' ? value : 'system';
}

class Motion {
  preference = $state<MotionPreference>(readStored());
  systemReduce = $state(reduceQuery?.matches ?? false);

  /** Effective level after resolving "system". */
  level = $derived<MotionLevel>(
    this.preference === 'system' ? (this.systemReduce ? 'reduced' : 'full') : this.preference,
  );

  constructor() {
    reduceQuery?.addEventListener('change', (e) => (this.systemReduce = e.matches));
  }

  set(preference: MotionPreference): void {
    this.preference = preference;
    if (preference === 'system') localStorage.removeItem(STORAGE_KEY);
    else localStorage.setItem(STORAGE_KEY, preference);
  }

  /** Duration in ms for a kind of animation at the current level. */
  duration(kind: 'micro' | 'view' | 'unlock'): number {
    if (this.level === 'none') return 0;
    return this.level === 'reduced' ? REDUCED[kind] : FULL[kind];
  }

  /** Whether spatial movement (translate, scale, rotate) is allowed. */
  get allowsMovement(): boolean {
    return this.level === 'full';
  }
}

export const motion = new Motion();

/**
 * Publishes the current level to CSS. Call once from the root component
 * inside an $effect so changes apply live, without a restart (V-05).
 */
export function applyMotionToDocument(): void {
  const root = document.documentElement;
  root.dataset.motion = motion.level;
  root.style.setProperty('--m-micro', `${motion.duration('micro')}ms`);
  root.style.setProperty('--m-view', `${motion.duration('view')}ms`);
  root.style.setProperty('--m-unlock', `${motion.duration('unlock')}ms`);
}
