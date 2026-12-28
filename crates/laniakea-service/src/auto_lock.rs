//! Locks the protected zones when the computer is left (INV-S10): it sleeps, its screen locks or the session ends.
//! The desktop app says what happened; what to do about it is decided here, from the user's settings.

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use laniakea_core::ZoneKind;

use crate::config::Config;
use crate::protected::close_every_zone;
use crate::state::Shared;

/// How often a lock that waits for a transfer looks whether it is over.
const LOOK_AGAIN: Duration = Duration::from_millis(250);

/// What the system told the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaving {
    Sleep,
    ScreenLocked,
    /// The user is back.
    ScreenUnlocked,
    /// Sign-out, restart or shutdown.
    SessionEnd,
}

pub struct AutoLock {
    state: Shared,
    screen_locked: AtomicBool,
}

impl AutoLock {
    pub(crate) fn new(state: Shared) -> AutoLock {
        AutoLock { state, screen_locked: AtomicBool::new(false) }
    }

    /// Locks every protected zone if what happened calls for it, and returns whether it did. The keys are gone from
    /// memory by then. Blocking: never call it on the service's own runtime.
    ///
    /// With the screen locked it waits for the files going to or from a protected zone, because locking would call the
    /// whole transfer off. If the user comes back first, nothing is locked. Sleep and the end of the session wait for
    /// nothing.
    pub fn on(&self, what: Leaving) -> bool {
        let config = Config::load(&self.state.config_path);
        match what {
            Leaving::ScreenUnlocked => {
                self.screen_locked.store(false, Ordering::SeqCst);
                false
            }
            Leaving::ScreenLocked => {
                self.screen_locked.store(true, Ordering::SeqCst);
                if !config.lock_on_screen_lock {
                    return false;
                }
                while self.state.jobs.protected_running() {
                    thread::sleep(LOOK_AGAIN);
                    if !self.screen_locked.load(Ordering::SeqCst) {
                        return false;
                    }
                }
                self.lock()
            }
            Leaving::Sleep => config.lock_on_sleep && self.lock(),
            Leaving::SessionEnd => self.lock(),
        }
    }

    fn lock(&self) -> bool {
        // An unlock that is still running ends first, so it cannot leave its zone open behind this.
        let _gate = self.state.zone_gate.blocking_lock();
        let known = !self.state.zone_ids.lock().unwrap_or_else(|p| p.into_inner()).is_empty();
        // With nothing open there is no key to wipe, and a guardian must not start just to be told so.
        let open = known || [ZoneKind::Private, ZoneKind::Hidden].into_iter().any(|zone| self.state.open_zones.any_open(zone));
        if open {
            close_every_zone(&self.state, self.state.library().as_deref());
        }
        open
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::jobs::JobKind;
    use crate::state::State;

    #[test]
    fn with_the_screen_locked_a_transfer_ends_first_or_the_user_comes_back() {
        let tmp = tempfile::tempdir().unwrap();
        let state = Arc::new(State::new(([127, 0, 0, 1], 1).into(), tmp.path().join("config.json"), tmp.path().join("library"), String::new()));
        let auto_lock = AutoLock::new(state.clone());
        for comes_back in [true, false] {
            let job = state.jobs.add(JobKind::Import, None, ZoneKind::Private, 1);
            thread::scope(|scope| {
                let waiting = scope.spawn(|| auto_lock.on(Leaving::ScreenLocked));
                thread::sleep(LOOK_AGAIN * 2);
                assert!(!waiting.is_finished(), "the transfer is still going");
                if comes_back {
                    assert!(!auto_lock.on(Leaving::ScreenUnlocked))
                } else {
                    state.jobs.finish(&job)
                }
                waiting.join().unwrap();
            });
            state.jobs.finish(&job);
        }
    }
}
