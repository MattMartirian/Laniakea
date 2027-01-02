//! Makes the thumbnails of Public that are still missing before anyone looks at them, so a folder just imported shows its
//! pictures at once. One at a time, and only while the app has nothing better to do. The protected zones are left out:
//! nothing in them is opened unless the user looks at it.

use std::collections::HashSet;
use std::sync::{Arc, Weak};
use std::time::Duration;

use laniakea_core::{Error, Library};
use tokio::task::spawn_blocking;

use crate::state::Shared;

/// How often it looks for new files.
const LOOK: Duration = Duration::from_secs(2);
/// How long it steps aside when something else needs the media worker or the disk.
const ASIDE: Duration = Duration::from_millis(100);

/// Whether something the user is waiting for is under way: a thumbnail on screen, a job or a backup.
fn busy(state: &Shared) -> bool {
    state.thumb_jobs.available_permits() < state.thumb_slots || state.backup.holds_files() || state.jobs.list().iter().any(|job| !job.finished && !job.paused)
}

pub async fn run(state: Shared) {
    state.wait_ready().await;
    // What was seen the last time, and what could not be made: a damaged picture is not tried again and again.
    let (mut of, mut mark, mut failed) = (Weak::<Library>::new(), None, HashSet::new());
    loop {
        tokio::time::sleep(LOOK).await;
        if busy(&state) {
            continue;
        }
        // The library is only held for one step at a time: a restore waits for everyone to let go of it.
        let Some(library) = state.library() else { continue };
        if !std::ptr::eq(of.as_ptr(), Arc::as_ptr(&library)) {
            (of, mark) = (Arc::downgrade(&library), None);
            failed.clear();
        }
        let before = mark;
        let look = spawn_blocking(move || {
            let now = library.public_mark()?;
            let missing = if before == Some(now) { Vec::new() } else { library.images_without_thumbnail()? };
            Ok::<_, Error>((now, missing))
        });
        let Ok(Ok((now, missing))) = look.await else { continue };
        mark = Some(now);
        for id in missing {
            if failed.contains(&id) {
                continue;
            }
            while busy(&state) {
                tokio::time::sleep(ASIDE).await;
            }
            let Some(library) = state.library().filter(|library| std::ptr::eq(of.as_ptr(), Arc::as_ptr(library))) else { break };
            let wanted = id.clone();
            match spawn_blocking(move || library.thumbnail(&wanted).map(drop)).await {
                Ok(Ok(())) => {}
                // Without a worker nothing can be made: the next change tries again.
                Ok(Err(Error::WorkerUnavailable)) => break,
                _ => {
                    failed.insert(id);
                }
            }
        }
    }
}
