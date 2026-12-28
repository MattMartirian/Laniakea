/**
 * Auto-lock: when the user has set a time, the protected zones lock by themselves after that many minutes
 * without a click, key press, scroll or pointer movement in the window. It does the same as the panic
 * shortcut, so everything on screen and in memory of those zones is cleared. While files are going to or from a
 * protected zone it waits: locking would call off all of a long transfer the user asked for and left running. A paused one
 * does not count, or it could keep the zones open for ever.
 *
 * The service counts too, from what is reported here, and locks even if this window hangs. The count of the window is what
 * clears the screen on time.
 */
import { api } from '../api';
import { jobs } from './jobs.svelte';
import { library } from './library.svelte';
import { settings } from './settings.svelte';

const ACTIVITY = ['pointerdown', 'pointermove', 'keydown', 'wheel', 'touchstart'] as const;

/** Activity is reported at most this often, so the service can lock this much later than the window, and never before. */
const REPORT_EVERY = 10_000;

const busy = (): boolean => jobs.running.some((job) => job.zone !== 'public' && !job.paused);

/** Starts watching. Returns a function that stops it. */
export function watchIdle(): () => void {
  const minutes = settings.autoLockMinutes;
  // If one does not get there, the next will: the service counts from the last that did.
  const send = (): void => void api.reportActivity(minutes).catch(() => {});
  if (minutes === 0) {
    send();
    return () => {};
  }

  let timer: ReturnType<typeof setTimeout> | undefined;
  let waiting: ReturnType<typeof setTimeout> | undefined;
  let again = false;
  const arm = (): void => {
    clearTimeout(timer);
    timer = setTimeout(() => (busy() ? arm() : void library.lockAll()), minutes * 60_000);
  };
  const report = (): void => {
    if (waiting !== undefined) {
      again = true;
      return;
    }
    send();
    waiting = setTimeout(() => {
      waiting = undefined;
      if (again) report();
    }, REPORT_EVERY);
    again = false;
  };
  const active = (): void => {
    arm();
    report();
  };
  const options = { passive: true, capture: true } as const;
  for (const name of ACTIVITY) window.addEventListener(name, active, options);
  active();
  return () => {
    clearTimeout(timer);
    clearTimeout(waiting);
    for (const name of ACTIVITY) window.removeEventListener(name, active, options);
  };
}
