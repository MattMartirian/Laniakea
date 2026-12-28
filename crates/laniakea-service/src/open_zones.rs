//! Which protected zones each session has open (INV-S3: per window, never global). The password is checked
//! by the key guardian (`protected.rs`); what an open zone holds comes from its encrypted index.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use laniakea_core::ZoneKind;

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

    /// Everything a session has open, zones first.
    pub fn of(&self, session: &str) -> Vec<ZoneKind> {
        let mut open: Vec<ZoneKind> = self.map().get(session).into_iter().flatten().copied().collect();
        open.sort_by_key(|zone| match zone {
            ZoneKind::Public | ZoneKind::Private => (0, String::new()),
            ZoneKind::Hidden => (1, String::new()),
            ZoneKind::Vault(id) => (2, id.to_string()),
        });
        open
    }

    pub fn any(&self) -> bool {
        self.map().values().any(|open| !open.is_empty())
    }

    /// Forgets one that is not open any more, in every session.
    pub fn forget(&self, zone: ZoneKind) {
        self.map().values_mut().for_each(|open| open.retain(|other| *other != zone));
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

    /// Closes every zone of every session: the library they belong to is being left.
    pub fn close_all(&self) {
        self.map().clear();
    }

    pub fn is_open(&self, session: &str, zone: ZoneKind) -> bool {
        self.map().get(session).is_some_and(|open| open.contains(&zone))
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

    #[test]
    fn closing_all_reaches_every_session() {
        let zones = OpenZones::default();
        zones.mark_open("a", ZoneKind::Private);
        zones.mark_open("b", ZoneKind::Hidden);
        zones.close_all();
        assert!(!zones.any_open(ZoneKind::Private) && !zones.any_open(ZoneKind::Hidden));
    }
}
