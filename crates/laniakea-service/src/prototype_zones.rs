//! PROTOTYPE ONLY, until encrypted zones arrive in 0.2.
//!
//! Private and Hidden open with fixed test passwords so the desktop app can
//! be tried end to end. They protect nothing: the passwords are public (this
//! file is in the repository) and the zones they open are always empty. No
//! file can be stored in them, because the library only writes to Public.
//! This whole module is replaced by real key slots (GDD 5.3) in 0.2.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use laniakea_core::{FolderNode, ZoneKind};

use crate::state::same_secret;

/// Test password of each protected zone. Not a secret; see the module note.
const TEST_PASSWORDS: [(ZoneKind, &str); 2] = [(ZoneKind::Private, "private"), (ZoneKind::Hidden, "hidden")];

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

    /// Opens `zone` for the session when the test password matches.
    pub fn unlock(&self, session: &str, zone: ZoneKind, password: &str) -> bool {
        let ok = TEST_PASSWORDS.iter().any(|(z, p)| *z == zone && same_secret(p, password));
        if ok {
            self.map().entry(session.to_owned()).or_default().insert(zone);
        }
        ok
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
        if self.is_open(session, ZoneKind::Private) {
            if let Some(private) = tree.iter_mut().find(|n| n.zone == ZoneKind::Private) {
                private.locked = false;
                private.count = Some(0);
            }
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
    fn test_passwords_open_zones_per_session() {
        let zones = OpenZones::default();
        assert!(!zones.unlock("a", ZoneKind::Private, "hidden"));
        assert!(zones.unlock("a", ZoneKind::Private, "private"));
        assert!(zones.is_open("a", ZoneKind::Private));
        assert!(!zones.is_open("b", ZoneKind::Private));
        assert!(zones.unlock("a", ZoneKind::Hidden, "hidden"));
        zones.lock("a", Some(ZoneKind::Private));
        assert!(!zones.is_open("a", ZoneKind::Private) && zones.is_open("a", ZoneKind::Hidden));
        zones.lock("a", None);
        assert!(!zones.is_open("a", ZoneKind::Hidden));
    }
}
