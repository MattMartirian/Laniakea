//! Long tasks the user starts on purpose (import, delete, export, move between zones) run as background
//! jobs, so the UI never waits on them. The UI polls `GET /api/jobs` for
//! their progress. Jobs report counts and opaque ids only: the UI already
//! knows the names it asked about. The one exception is the file that made an
//! import or a move be called off, which goes away with the job.

use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use laniakea_core::{Error, ImportReport, Watch, ZoneKind};
use serde::Serialize;
use serde_json::Value;

use crate::state::secret;

/// Finished jobs stay listed this long, so every poller sees them end.
const KEEP_FINISHED: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum JobKind {
    Import,
    Delete,
    Export,
    Move,
    /// A folder is given a password of its own, or loses it.
    Protect,
    Unprotect,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobView {
    pub id: String,
    pub kind: JobKind,
    /// Destination folder of an import or a move.
    pub folder_id: Option<String>,
    pub total: u64,
    pub done: u64,
    /// The same in bytes, which moves also in the middle of a big file. Both are 0 when it is not known.
    pub total_bytes: u64,
    pub done_bytes: u64,
    /// Not supported (an import of a file that is not an image).
    pub skipped: u64,
    pub failed: u64,
    /// Originals of a move that could not be deleted, though their copies arrived.
    pub kept: u64,
    /// Why it was called off, as an error code. Nothing was changed, other than what `done` says.
    pub problem: Option<&'static str>,
    /// The name of the file it was called off for.
    pub blocked: Option<String>,
    pub finished: bool,
    pub paused: bool,
    /// Whether it can be paused or cancelled now. Not once what it did is final.
    pub stoppable: bool,
}

/// How a job stands with the user.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Order {
    Go,
    Pause,
    Cancel,
    /// What it did is final, so it goes on to its end.
    Settled,
}

/// What the user wants of a job. The thread that does the work asks as it goes, and waits here while it is paused.
struct Control {
    order: Mutex<Order>,
    changed: Condvar,
}

impl Control {
    fn order(&self) -> MutexGuard<'_, Order> {
        self.order.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Gives an order, unless it is late for it or it was cancelled. Says whether it was taken.
    fn give(&self, order: Order) -> bool {
        let mut now = self.order();
        let taken = matches!(*now, Order::Go | Order::Pause);
        if taken {
            *now = order;
            self.changed.notify_all();
        }
        taken
    }

    /// Lets the job go on if it is paused.
    fn wake(&self) {
        let mut now = self.order();
        if *now == Order::Pause {
            *now = Order::Go;
            self.changed.notify_all();
        }
    }

    /// Answers once it is not paused.
    fn ask(&self) -> Result<MutexGuard<'_, Order>, Error> {
        let now = self.changed.wait_while(self.order(), |order| *order == Order::Pause).unwrap_or_else(|p| p.into_inner());
        if *now == Order::Cancel { Err(Error::Cancelled) } else { Ok(now) }
    }
}

/// A job, for the thread that does it.
pub struct Work<'a> {
    jobs: &'a Jobs,
    id: &'a str,
    control: Arc<Control>,
}

impl Work<'_> {
    /// Waits while it is paused. An error means that the user cancelled it.
    pub fn check(&self) -> Result<(), Error> {
        self.control.ask().map(drop)
    }

    /// Counts bytes that were gone through, of `total`.
    pub fn advance(&self, bytes: u64, total: u64) {
        self.jobs.edit(self.id, |entry| {
            entry.view.done_bytes = (entry.view.done_bytes + bytes).min(total);
            entry.view.total_bytes = total;
        });
    }

    fn at(&self, done: u64, total: u64) {
        self.jobs.edit(self.id, |entry| {
            // Parts that are over count whole.
            entry.view.done_bytes = entry.bytes_before + done;
            entry.view.total_bytes = (entry.bytes_before + total).max(entry.view.total_bytes);
        });
    }

    /// Starts another part, which can be stopped too. What the parts before it did stays.
    pub fn next_part(&self) {
        self.jobs.edit(self.id, |entry| {
            entry.kept_counts = entry.counts();
            entry.bytes_before = entry.view.done_bytes;
        });
        let mut order = self.control.order();
        // What the user asked for between two parts still counts.
        if *order == Order::Settled {
            *order = Order::Go;
        }
    }

    fn settle(&self) -> Result<(), Error> {
        self.control.ask().map(|mut order| *order = Order::Settled)
    }
}

/// How many went, and how many did not.
impl Watch<(u64, u64)> for Work<'_> {
    fn step(&mut self, (done, failed): (u64, u64)) {
        self.jobs.step(self.id, done, 0, failed);
    }

    fn check(&self) -> Result<(), Error> {
        Work::check(self)
    }

    fn at(&self, done: u64, total: u64) {
        Work::at(self, done, total);
    }

    fn settle(&mut self) -> Result<(), Error> {
        Work::settle(self)
    }
}

impl Watch<ImportReport> for Work<'_> {
    fn step(&mut self, what: ImportReport) {
        self.jobs.step(self.id, what.imported, what.skipped, what.failed);
    }

    fn check(&self) -> Result<(), Error> {
        Work::check(self)
    }

    fn at(&self, done: u64, total: u64) {
        Work::at(self, done, total);
    }

    fn settle(&mut self) -> Result<(), Error> {
        Work::settle(self)
    }
}

struct Entry {
    view: JobView,
    /// Which zone the job writes to, or reads from when it exports. A move belongs to the least visible of its zones.
    /// Public jobs are never forgotten on a lock.
    zone: ZoneKind,
    /// What a move did, for whoever asks once it ends.
    result: Option<Value>,
    finished_at: Option<Instant>,
    control: Arc<Control>,
    /// What stays done if it is called off: the parts before this one.
    kept_counts: (u64, u64, u64),
    bytes_before: u64,
}

impl Entry {
    fn counts(&self) -> (u64, u64, u64) {
        (self.view.done, self.view.skipped, self.view.failed)
    }
}

/// Forgetting a paused job lets its thread go on, to find that its zone is locked.
impl Drop for Entry {
    fn drop(&mut self) {
        self.control.wake();
    }
}

#[derive(Default)]
pub struct Jobs {
    entries: Mutex<Vec<Entry>>,
}

impl Jobs {
    fn entries(&self) -> MutexGuard<'_, Vec<Entry>> {
        self.entries.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn edit(&self, id: &str, change: impl FnOnce(&mut Entry)) {
        if let Some(entry) = self.entries().iter_mut().find(|e| e.view.id == id) {
            change(entry);
        }
    }

    /// Registers a job and returns its id.
    pub fn add(&self, kind: JobKind, folder_id: Option<String>, zone: ZoneKind, total: u64) -> String {
        let id = secret()[..32].to_owned();
        let view = JobView {
            id: id.clone(),
            kind,
            folder_id,
            total,
            done: 0,
            total_bytes: 0,
            done_bytes: 0,
            skipped: 0,
            failed: 0,
            kept: 0,
            problem: None,
            blocked: None,
            finished: false,
            paused: false,
            stoppable: true,
        };
        let control = Arc::new(Control { order: Mutex::new(Order::Go), changed: Condvar::new() });
        self.entries().push(Entry { view, zone, result: None, finished_at: None, control, kept_counts: (0, 0, 0), bytes_before: 0 });
        id
    }

    /// Takes a job up, for the thread that does it. One that is already forgotten runs on its own.
    pub fn work<'a>(&'a self, id: &'a str) -> Work<'a> {
        let control = self.entries().iter().find(|e| e.view.id == id).map(|e| e.control.clone());
        Work { jobs: self, id, control: control.unwrap_or_else(|| Arc::new(Control { order: Mutex::new(Order::Go), changed: Condvar::new() })) }
    }

    fn give(&self, id: &str, order: Order) -> bool {
        self.entries().iter().find(|e| e.view.id == id && !e.view.finished).is_some_and(|e| e.control.give(order))
    }

    /// Holds a job where it is. Says whether it could still be done, like the next two.
    pub fn pause(&self, id: &str) -> bool {
        self.give(id, Order::Pause)
    }

    pub fn resume(&self, id: &str) -> bool {
        self.give(id, Order::Go)
    }

    /// Asks a job to stop, paused or not. It ends on its own once what it was doing is taken back.
    pub fn cancel(&self, id: &str) -> bool {
        self.give(id, Order::Cancel)
    }

    pub fn cancel_all(&self) {
        self.entries().iter().for_each(|e| {
            e.control.give(Order::Cancel);
        });
    }

    pub fn any_paused(&self) -> bool {
        self.entries().iter().any(|e| !e.view.finished && *e.control.order() == Order::Pause)
    }

    /// Drops every job of a zone that just locked: its folder ids and counts must not outlive the unlock.
    pub fn forget_zone(&self, zone: ZoneKind) {
        self.entries().retain(|e| e.zone != zone);
    }

    /// Drops the jobs of everything but Public: it all locked.
    pub fn forget_protected(&self) {
        self.entries().retain(|e| e.zone == ZoneKind::Public);
    }

    /// Whether files are going to, or coming from, a protected zone right now. One that is paused does not count: it
    /// could keep the zone open for ever.
    pub fn protected_running(&self) -> bool {
        self.entries().iter().any(|e| e.zone != ZoneKind::Public && !e.view.finished && *e.control.order() != Order::Pause)
    }

    /// Records one more unit of work on a job.
    pub fn step(&self, id: &str, done: u64, skipped: u64, failed: u64) {
        if let Some(entry) = self.entries().iter_mut().find(|e| e.view.id == id) {
            entry.view.done += done;
            entry.view.skipped += skipped;
            entry.view.failed += failed;
        }
    }

    /// Notes how many originals stayed because they could not be deleted.
    pub fn keep(&self, id: &str, kept: u64) {
        if let Some(entry) = self.entries().iter_mut().find(|e| e.view.id == id) {
            entry.view.kept = kept;
        }
    }

    /// The folder has another id now.
    pub fn set_folder(&self, id: &str, folder: String) {
        if let Some(entry) = self.entries().iter_mut().find(|e| e.view.id == id) {
            entry.view.folder_id = Some(folder);
        }
    }

    /// How many bytes it will go through, when that is known before it starts.
    pub fn set_bytes(&self, id: &str, total: u64) {
        self.edit(id, |entry| entry.view.total_bytes = total);
    }

    pub fn set_result(&self, id: &str, result: Value) {
        if let Some(entry) = self.entries().iter_mut().find(|e| e.view.id == id) {
            entry.result = Some(result);
        }
    }

    /// What a job did, with the zone it belongs to.
    pub fn result(&self, id: &str) -> Option<(ZoneKind, Value)> {
        self.entries().iter().find(|e| e.view.id == id).and_then(|e| Some((e.zone, e.result.clone()?)))
    }

    /// Ends a job that the user stopped between two things: the ones it had done stay done.
    pub fn stop(&self, id: &str) {
        self.edit(id, |entry| entry.view.problem = Some("cancelled"));
        self.finish(id);
    }

    /// Ends a job that was called off: what it had counted was taken back.
    pub fn call_off(&self, id: &str, problem: &'static str, blocked: Option<String>) {
        if let Some(entry) = self.entries().iter_mut().find(|e| e.view.id == id) {
            (entry.view.done, entry.view.skipped, entry.view.failed) = entry.kept_counts;
            (entry.view.problem, entry.view.blocked) = (Some(problem), blocked);
        }
        self.finish(id);
    }

    pub fn finish(&self, id: &str) {
        if let Some(entry) = self.entries().iter_mut().find(|e| e.view.id == id) {
            entry.view.finished = true;
            entry.finished_at = Some(Instant::now());
        }
    }

    /// Running jobs and recently finished ones, oldest first.
    pub fn list(&self) -> Vec<JobView> {
        let mut entries = self.entries();
        entries.retain(|e| e.finished_at.is_none_or(|t| t.elapsed() < KEEP_FINISHED));
        let now = |e: &Entry| {
            let order = *e.control.order();
            let stoppable = !e.view.finished && matches!(order, Order::Go | Order::Pause);
            JobView { paused: stoppable && order == Order::Pause, stoppable, ..e.view.clone() }
        };
        entries.iter().map(now).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zone_lock_forgets_that_zones_jobs_only() {
        let jobs = Jobs::default();
        let public = jobs.add(JobKind::Import, Some("a".into()), ZoneKind::Public, 1);
        jobs.add(JobKind::Import, Some("b".into()), ZoneKind::Private, 1);
        jobs.forget_zone(ZoneKind::Private);
        let left = jobs.list();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, public);
    }

    #[test]
    fn a_paused_job_waits_until_it_is_resumed_cancelled_or_its_zone_locks() {
        for (end, wanted) in [("resume", true), ("cancel", false), ("lock", true)] {
            let jobs = Jobs::default();
            let id = jobs.add(JobKind::Import, None, ZoneKind::Private, 1);
            assert!(jobs.pause(&id) && jobs.any_paused());
            assert!(!jobs.protected_running(), "it does not keep the zones open");
            assert!(jobs.list()[0].paused);
            std::thread::scope(|threads| {
                let (tell, told) = std::sync::mpsc::channel();
                let work = jobs.work(&id);
                threads.spawn(move || tell.send(work.check().is_ok()).unwrap());
                assert!(told.recv_timeout(Duration::from_millis(100)).is_err(), "it waits");
                match end {
                    "resume" => assert!(jobs.resume(&id)),
                    "cancel" => assert!(jobs.cancel(&id)),
                    _ => jobs.forget_protected(),
                }
                assert_eq!(told.recv_timeout(Duration::from_secs(5)).unwrap(), wanted, "{end}");
            });
        }
    }

    #[test]
    fn a_job_is_not_stopped_once_it_is_final_or_cancelled() {
        let jobs = Jobs::default();
        let id = jobs.add(JobKind::Move, None, ZoneKind::Public, 2);
        let work = jobs.work(&id);
        work.settle().unwrap();
        assert!(!jobs.pause(&id) && !jobs.cancel(&id) && !jobs.list()[0].stoppable);
        assert!(work.check().is_ok());
        // Another part can be, and what the first one did stays.
        jobs.step(&id, 1, 0, 0);
        work.next_part();
        jobs.step(&id, 1, 0, 0);
        assert!(jobs.cancel(&id) && !jobs.resume(&id));
        assert!(matches!(work.settle(), Err(Error::Cancelled)));
        jobs.call_off(&id, "cancelled", None);
        assert_eq!(jobs.list()[0].done, 1);
        assert!(!jobs.cancel(&id));
    }

    #[test]
    fn jobs_count_and_finish() {
        let jobs = Jobs::default();
        let id = jobs.add(JobKind::Import, None, ZoneKind::Public, 3);
        jobs.step(&id, 1, 0, 0);
        jobs.step(&id, 0, 1, 0);
        let view = &jobs.list()[0];
        assert_eq!((view.done, view.skipped, view.finished), (1, 1, false));
        jobs.finish(&id);
        assert!(jobs.list()[0].finished);
    }
}
