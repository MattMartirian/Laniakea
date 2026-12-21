//! Long tasks the user starts on purpose (import, delete) run as background
//! jobs, so the UI never waits on them. The UI polls `GET /api/jobs` for
//! their progress. Jobs report counts and opaque ids only: the UI already
//! knows the names it asked about.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::state::secret;

/// Finished jobs stay listed this long, so every poller sees them end.
const KEEP_FINISHED: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum JobKind {
    Import,
    Delete,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobView {
    pub id: String,
    pub kind: JobKind,
    /// Destination folder of an import.
    pub folder_id: Option<String>,
    pub total: u64,
    pub done: u64,
    /// Not supported (an import of a file that is not an image).
    pub skipped: u64,
    pub failed: u64,
    pub finished: bool,
}

struct Entry {
    view: JobView,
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
    pub fn add(&self, kind: JobKind, folder_id: Option<String>, total: u64) -> String {
        let id = secret()[..32].to_owned();
        let view = JobView { id: id.clone(), kind, folder_id, total, done: 0, skipped: 0, failed: 0, finished: false };
        self.entries().push(Entry { view, finished_at: None });
        id
    }

    /// Records one more unit of work on a job.
    pub fn step(&self, id: &str, done: u64, skipped: u64, failed: u64) {
        if let Some(entry) = self.entries().iter_mut().find(|e| e.view.id == id) {
            entry.view.done += done;
            entry.view.skipped += skipped;
            entry.view.failed += failed;
        }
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
    fn jobs_count_and_finish() {
        let jobs = Jobs::default();
        let id = jobs.add(JobKind::Import, None, 3);
        jobs.step(&id, 1, 0, 0);
        jobs.step(&id, 0, 1, 0);
        let view = &jobs.list()[0];
        assert_eq!((view.done, view.skipped, view.finished), (1, 1, false));
        jobs.finish(&id);
        assert!(jobs.list()[0].finished);
    }
}
