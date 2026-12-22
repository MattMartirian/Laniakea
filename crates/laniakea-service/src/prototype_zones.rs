//! Which protected zones each session has open, and what the tree shows for them.
//!
//! Opening is real now: the password is checked by the key guardian (`protected.rs`). What is still a
//! prototype is what an open zone contains: it is always empty and read-only, because the library only
//! writes to Public. Steps 4 to 6 of docs/protected-zones.md replace that with the encrypted index.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use laniakea_core::{FolderNode, ZoneKind};


pub const HIDDEN_ROOT: &str = "zone-hidden";

/// Zones each session has opened (INV-S3: per client, never global).
#[derive(Default)]
pub struct OpenZones {
    by_session: Mutex<HashMap<String, HashSet<ZoneKind>>>,
}

impl OpenZones {
    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<String, HashSet<ZoneKind>>> {
        self.by_session.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Records that the guardian opened `zone` for the session.
    pub fn mark_open(&self, session: &str, zone: ZoneKind) {
        self.map().entry(session.to_owned()).or_default().insert(zone);
    }

    /// True while any session has `zone` open (its key must stay in the guardian).
    pub fn any_open(&self, zone: ZoneKind) -> bool {
        self.map().values().any(|open| open.contains(&zone))
    }

    /// Closes one zone, or every zone when `zone` is None.
    pub fn lock(&self, session: &str, zone: Option<ZoneKind>) {
        let mut map = self.map();
        match zone {
            Some(zone) => {
                if let Some(open) = map.get_mut(session) {
                    open.remove(&zone);
                }
            }
            None => {
                map.remove(session);
            }
        }
    }

    pub fn is_open(&self, session: &str, zone: ZoneKind) -> bool {
        self.map().get(session).is_some_and(|open| open.contains(&zone))
    }

    /// Shows the session's open zones in the tree: Private unlocked and
    /// empty, Hidden added (it is never listed otherwise, INV-S6).
    pub fn apply(&self, session: &str, tree: &mut Vec<FolderNode>) {
        if self.is_open(session, ZoneKind::Private)
            && let Some(private) = tree.iter_mut().find(|n| n.zone == ZoneKind::Private)
        {
            private.locked = false;
            private.count = Some(0);
        }
        if self.is_open(session, ZoneKind::Hidden) {
            tree.push(FolderNode {
                id: HIDDEN_ROOT.to_owned(),
                name: String::new(),
                zone: ZoneKind::Hidden,
                zone_root: true,
                count: Some(0),
                locked: false,
                children: Vec::new(),
            });
        }
    }

    /// Root id of a protected zone this session has open, if `folder` is one.
    pub fn open_root(&self, session: &str, folder: &str) -> bool {
        (folder == laniakea_core::PRIVATE_ROOT && self.is_open(session, ZoneKind::Private))
            || (folder == HIDDEN_ROOT && self.is_open(session, ZoneKind::Hidden))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zones_are_open_per_session_and_counted_across_them() {
        let zones = OpenZones::default();
        zones.mark_open("a", ZoneKind::Private);
        assert!(zones.is_open("a", ZoneKind::Private));
        assert!(!zones.is_open("b", ZoneKind::Private));
        assert!(zones.any_open(ZoneKind::Private) && !zones.any_open(ZoneKind::Hidden));
        zones.mark_open("a", ZoneKind::Hidden);
        zones.lock("a", Some(ZoneKind::Private));
        assert!(!zones.is_open("a", ZoneKind::Private) && zones.is_open("a", ZoneKind::Hidden));
        zones.lock("a", None);
        assert!(!zones.any_open(ZoneKind::Hidden));
    }
}
