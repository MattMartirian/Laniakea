//! Long tasks the user starts on purpose (import, delete, export, move between zones) run as background
//! jobs, so the UI never waits on them. The UI polls `GET /api/jobs` for
//! their progress. Jobs report counts and opaque ids only: the UI already
//! knows the names it asked about. The one exception is the file that made an
//! import or a move be called off, which goes away with the job.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use laniakea_core::ZoneKind;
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
    /// Not supported (an import of a file that is not an image).
    pub skipped: u64,
    pub failed: u64,
    /// Originals of a move that could not be deleted, though their copies arrived.
    pub kept: u64,
    /// Why it was called off, as an error code. Nothing was changed.
    pub problem: Option<&'static str>,
    /// The name of the file it was called off for.
    pub blocked: Option<String>,
    pub finished: bool,
}

struct Entry {
    view: JobView,
    /// Which zone the job writes to, or reads from when it exports. A move belongs to the least visible of its zones.
    /// Public jobs are never forgotten on a lock.
    zone: ZoneKind,
    /// What a move did, for whoever asks once it ends.
    result: Option<Value>,
    finished_at: Option<Instant>,
}

#[derive(Default)]
pub struct Jobs {
    entries: Mutex<Vec<Entry>>,
}

impl Jobs {
    fn entries(&self) -> std::sync::MutexGuard<'_, Vec<Entry>> {
        self.entries.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Registers a job and returns its id.
    pub fn add(&self, kind: JobKind, folder_id: Option<String>, zone: ZoneKind, total: u64) -> String {
        let id = secret()[..32].to_owned();
        let view = JobView { id: id.clone(), kind, folder_id, total, done: 0, skipped: 0, failed: 0, kept: 0, problem: None, blocked: None, finished: false };
        self.entries().push(Entry { view, zone, result: None, finished_at: None });
        id
    }

    /// Drops every job of a zone that just locked: its folder ids and counts must not outlive the unlock.
    pub fn forget_zone(&self, zone: ZoneKind) {
        self.entries().retain(|e| e.zone != zone);
    }

    /// Drops the jobs of everything but Public: it all locked.
    pub fn forget_protected(&self) {
        self.entries().retain(|e| e.zone == ZoneKind::Public);
    }

    /// Whether files are going to, or coming from, a protected zone right now.
    pub fn protected_running(&self) -> bool {
        self.entries().iter().any(|e| e.zone != ZoneKind::Public && !e.view.finished)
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

    pub fn set_result(&self, id: &str, result: Value) {
        if let Some(entry) = self.entries().iter_mut().find(|e| e.view.id == id) {
            entry.result = Some(result);
        }
    }

    /// What a job did, with the zone it belongs to.
    pub fn result(&self, id: &str) -> Option<(ZoneKind, Value)> {
        self.entries().iter().find(|e| e.view.id == id).and_then(|e| Some((e.zone, e.result.clone()?)))
    }

    /// Ends a job that was called off: what it had counted was taken back.
    pub fn call_off(&self, id: &str, problem: &'static str, blocked: Option<String>) {
        if let Some(entry) = self.entries().iter_mut().find(|e| e.view.id == id) {
            (entry.view.done, entry.view.skipped, entry.view.failed) = (0, 0, 0);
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
        entries.iter().map(|e| e.view.clone()).collect()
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
