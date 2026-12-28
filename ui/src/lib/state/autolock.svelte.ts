/**
 * Auto-lock: when the user has set a time, the protected zones lock by themselves after that many minutes
 * without a click, key press, scroll or pointer movement in the window. It does the same as the panic
 * shortcut, so everything on screen and in memory of those zones is cleared. While files are going to or from a
 * protected zone it waits: locking would call off all of a long transfer the user asked for and left running.
 */
import { jobs } from './jobs.svelte';
import { library } from './library.svelte';
import { settings } from './settings.svelte';

const ACTIVITY = ['pointerdown', 'pointermove', 'keydown', 'wheel', 'touchstart'] as const;

const busy = (): boolean => jobs.running.some((job) => job.zone !== 'public');

/** Starts watching while `active` is true and a time is set. Returns a function that stops it. */
export function watchIdle(): () => void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const arm = (): void => {
    clearTimeout(timer);
    const minutes = settings.autoLockMinutes;
    if (minutes > 0) timer = setTimeout(() => (busy() ? arm() : void library.lockAll()), minutes * 60_000);
  };
  const options = { passive: true, capture: true } as const;
  for (const name of ACTIVITY) window.addEventListener(name, arm, options);
  arm();
  return () => {
    clearTimeout(timer);
    for (const name of ACTIVITY) window.removeEventListener(name, arm, options);
  };
}
