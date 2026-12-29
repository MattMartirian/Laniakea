//! Locks the protected zones when the computer is left (INV-S10): it sleeps, its screen locks or the session ends, or
//! nobody uses the app for the time the user chose. They also lock when the process with their keys ends. The desktop
//! app says what happened to the computer, and the window that somebody is using it. What to do about it is decided here,
//! so a window that hangs cannot leave a zone open.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;

use tokio::sync::watch;
use tokio::time::{Instant, sleep_until};

use crate::config::Config;
use crate::protected::close_every_zone;
use crate::state::{Shared, State};

/// How often a lock that waits for a transfer looks whether it is over.
const LOOK_AGAIN: Duration = Duration::from_millis(250);

/// How often it looks whether the guardian is still there.
const GUARDIAN_LOOK: Duration = Duration::from_secs(1);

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

/// When the zones lock if the app is not used again: the moment, and how long that is since it was. `None` is never.
pub struct Idle(watch::Sender<Option<(Instant, Duration)>>);

impl Default for Idle {
    fn default() -> Self {
        Idle(watch::Sender::new(None))
    }
}

impl Idle {
    /// Somebody is using the app. The zones lock after `limit` without this being called again; never, if it is `None`.
    pub fn used(&self, limit: Option<Duration>) {
        self.0.send_replace(limit.map(|limit| (Instant::now() + limit, limit)));
    }
}

pub struct AutoLock {
    state: Shared,
    screen_locked: AtomicBool,
    /// Tells the window that the zones locked by themselves.
    tell: Arc<OnceLock<Box<dyn Fn() + Send + Sync>>>,
}

impl AutoLock {
    pub(crate) fn new(state: Shared) -> AutoLock {
        AutoLock { state, screen_locked: AtomicBool::new(false), tell: Arc::default() }
    }

    /// What to do when the zones lock because nobody used the app, or because their keys were lost. Only the first call counts.
    pub fn when_idle(&self, tell: impl Fn() + Send + Sync + 'static) {
        let _ = self.tell.set(Box::new(tell));
    }

    /// Locks the zones when their time without use is over, for as long as the service runs.
    pub(crate) fn watch_idle(&self) {
        let (state, tell) = (self.state.clone(), self.tell.clone());
        let mut idle = state.idle.0.subscribe();
        tokio::spawn(async move {
            loop {
                let now = *idle.borrow_and_update();
                let Some((until, limit)) = now else {
                    // It cannot fail: the sender lives in the state, which this holds.
                    let _ = idle.changed().await;
                    continue;
                };
                tokio::select! {
                    _ = idle.changed() => continue,
                    () = sleep_until(until) => {}
                }
                // Locking would call off all of a long transfer that the user left running. It starts to count again.
                if state.jobs.protected_running() {
                    state.idle.used(Some(limit));
                    continue;
                }
                let locking = state.clone();
                if tokio::task::spawn_blocking(move || lock(&locking)).await.unwrap_or(false)
                    && let Some(tell) = tell.get()
                {
                    tell();
                }
                // Until it is used again, unless it was meanwhile.
                state.idle.0.send_if_modified(|next| {
                    let same = *next == now;
                    if same {
                        *next = None;
                    }
                    same
                });
            }
        });
    }

    /// Locks the zones if the guardian ends by itself. Their keys went with it, but their indexes would stay open here,
    /// and the window would show zones where nothing can be read.
    pub(crate) fn watch_guardian(&self) {
        let (state, tell) = (self.state.clone(), self.tell.clone());
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(GUARDIAN_LOOK).await;
                if !state.guardian.was_lost() {
                    continue;
                }
                let locking = state.clone();
                if tokio::task::spawn_blocking(move || lock(&locking)).await.unwrap_or(false)
                    && let Some(tell) = tell.get()
                {
                    tell();
                }
            }
        });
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
                lock(&self.state)
            }
            Leaving::Sleep => config.lock_on_sleep && lock(&self.state),
            Leaving::SessionEnd => lock(&self.state),
        }
    }
}

/// Locks everything, and returns whether something was open. Blocking.
fn lock(state: &State) -> bool {
    // An unlock that is still running ends first, so it cannot leave its zone open behind this.
    let _gate = state.zone_gate.blocking_lock();
    let known = !state.zone_ids.lock().unwrap_or_else(|p| p.into_inner()).is_empty();
    // With nothing open there is no key to wipe, and a guardian must not start just to be told so.
    let open = known || state.open_zones.any();
    if open {
        close_every_zone(state, state.library().as_deref());
    }
    open
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use laniakea_core::ZoneKind;

    use super::*;
    use crate::jobs::JobKind;

    fn state(home: &std::path::Path) -> Shared {
        Arc::new(State::new(([127, 0, 0, 1], 1).into(), home.join("config.json"), home.join("library"), false, String::new()))
    }

    #[test]
    fn the_zones_lock_when_the_app_is_not_used_but_not_during_a_transfer() {
        let tmp = tempfile::tempdir().unwrap();
        let state = state(tmp.path());
        let auto_lock = AutoLock::new(state.clone());
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async { auto_lock.watch_idle() });
        let (told, locked) = mpsc::channel();
        auto_lock.when_idle(move || told.send(()).unwrap());
        let limit = Duration::from_millis(400);
        let open = || state.open_zones.mark_open("a", ZoneKind::Private);

        open();
        // Used now and then, for longer than the limit.
        for _ in 0..6 {
            state.idle.used(Some(limit));
            assert!(locked.recv_timeout(limit / 4).is_err());
        }
        let job = state.jobs.add(JobKind::Import, None, ZoneKind::Private, 1);
        assert!(locked.recv_timeout(limit * 3).is_err() && state.open_zones.any(), "the transfer is still going");
        state.jobs.finish(&job);
        locked.recv_timeout(limit * 10).unwrap();
        assert!(!state.open_zones.any());

        // Used again, and then with the setting off.
        open();
        state.idle.used(Some(limit));
        locked.recv_timeout(limit * 10).unwrap();
        open();
        state.idle.used(Some(limit));
        state.idle.used(None);
        assert!(locked.recv_timeout(limit * 3).is_err() && state.open_zones.any());
    }

    #[test]
    fn with_the_screen_locked_a_transfer_ends_first_or_the_user_comes_back() {
        let tmp = tempfile::tempdir().unwrap();
        let state = state(tmp.path());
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
