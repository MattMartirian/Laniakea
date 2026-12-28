//! Following a tag rename into a zone that was locked when it happened (docs/tags.md part 2).
//!
//! A locked zone cannot be read, so it cannot be asked whether it has the tag. Instead the rename is noted
//! inside the encrypted index of each open protected zone that held the tag (never in the Public index, which
//! has no key), together with the zones that already followed. When a zone opens, the notes of the other open
//! zones that name a tag it has are either applied at once or offered to the user, depending on the setting.
//! A note goes away when every protected zone has followed it. Nothing here writes to a locked zone.

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::error::{Error, Result};
use crate::ids;
use crate::library::Library;
use crate::model::ZoneKind;
use crate::zones::ZoneRegistry;

/// A rename a zone has not followed yet.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PendingRename {
    pub id: String,
    pub old: String,
    pub new: String,
    /// The zone that would follow it.
    pub zone: ZoneKind,
}

fn kinds(text: &str) -> Vec<ZoneKind> {
    serde_json::from_str(text).unwrap_or_default()
}

fn has_tag(conn: &Connection, name: &str, not_after: Option<i64>) -> bool {
    conn.query_row("SELECT updated FROM tags WHERE name = ?1 COLLATE NOCASE", [name], |r| r.get::<_, i64>(0))
        .optional()
        .ok()
        .flatten()
        .is_some_and(|updated| not_after.is_none_or(|at| updated <= at))
}

struct Note {
    id: String,
    old: String,
    new: String,
    at: i64,
    applied: Vec<ZoneKind>,
}

impl Library {
    fn protected_kinds(&self) -> Vec<ZoneKind> {
        ZoneRegistry::load(&self.layout).map(|r| r.protected().collect()).unwrap_or_default()
    }

    /// The open protected zones whose index has this tag.
    pub(crate) fn zones_with_tag(&self, name: &str, open: &[ZoneKind]) -> Vec<ZoneKind> {
        open.iter().copied().filter(|z| *z != ZoneKind::Public && self.with_index(*z, |c| Ok(has_tag(c, name, None))).unwrap_or(false)).collect()
    }

    /// Notes a rename in each holder, unless every protected zone is open and has already followed it.
    pub(crate) fn record_tag_rename(&self, old: &str, new: &str, holders: &[ZoneKind], open: &[ZoneKind]) {
        let protected = self.protected_kinds();
        if protected.iter().all(|z| open.contains(z)) {
            return;
        }
        let applied: Vec<ZoneKind> = open.iter().copied().filter(|z| *z != ZoneKind::Public).collect();
        let applied = serde_json::to_string(&applied).unwrap_or_else(|_| "[]".into());
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        for zone in holders {
            let id = ids::new_id();
            let _ = self.with_zone(*zone, |c| {
                c.execute("INSERT INTO tag_renames (id, old, new, at, applied) VALUES (?1, ?2, ?3, ?4, ?5)", params![id, old, new, at, applied])?;
                Ok(())
            });
        }
    }

    fn notes_of(&self, holder: ZoneKind) -> Vec<Note> {
        self.with_zone(holder, |c| {
            let mut stmt = c.prepare("SELECT id, old, new, at, applied FROM tag_renames ORDER BY at")?;
            Ok(stmt
                .query_map([], |r| Ok(Note { id: r.get(0)?, old: r.get(1)?, new: r.get(2)?, at: r.get(3)?, applied: kinds(&r.get::<_, String>(4)?) }))?
                .collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .unwrap_or_default()
    }

    /// What `zone` (which must be open) has not followed yet, from the notes of the other open zones.
    pub fn pending_tag_renames(&self, zone: ZoneKind, open: &[ZoneKind]) -> Vec<PendingRename> {
        if zone == ZoneKind::Public || !open.contains(&zone) {
            return Vec::new();
        }
        let mut found: Vec<PendingRename> = Vec::new();
        for holder in open.iter().copied().filter(|h| *h != zone && *h != ZoneKind::Public) {
            for note in self.notes_of(holder) {
                if note.applied.contains(&zone) || found.iter().any(|f| f.id == note.id) {
                    continue;
                }
                // Only a tag that was not touched after the rename is the one it was about.
                if self.with_zone(zone, |c| Ok(has_tag(c, &note.old, Some(note.at)))).unwrap_or(false) {
                    found.push(PendingRename { id: note.id, old: note.old, new: note.new, zone });
                }
            }
        }
        found
    }

    /// Every rename an open zone has not followed.
    pub fn pending_tag_renames_across(&self, open: &[ZoneKind]) -> Vec<PendingRename> {
        open.iter().flat_map(|z| self.pending_tag_renames(*z, open)).collect()
    }

    /// Marks a rename as handled for `zone`, in every open zone that notes it, and drops the notes that every
    /// protected zone has now handled. With `apply`, `zone` follows the rename first.
    pub fn settle_tag_rename(&self, zone: ZoneKind, id: &str, apply: bool, open: &[ZoneKind]) -> Result<()> {
        if zone == ZoneKind::Public || !open.contains(&zone) || !ids::is_valid_id(id) {
            return Err(Error::NotFound);
        }
        let note = open
            .iter()
            .copied()
            .filter(|h| *h != zone && *h != ZoneKind::Public)
            .find_map(|h| self.notes_of(h).into_iter().find(|n| n.id == id))
            .ok_or(Error::NotFound)?;
        if apply {
            match self.with_zone(zone, |c| Self::rename_tag_in(c, &note.old, &note.new)) {
                Ok(_) | Err(Error::NotFound) => {}
                Err(other) => return Err(other),
            }
            self.settle_file_vaults();
        }
        let protected = self.protected_kinds();
        for holder in open.iter().copied().filter(|h| *h != ZoneKind::Public) {
            let _ = self.with_zone(holder, |c| {
                let Some(text) = c.query_row("SELECT applied FROM tag_renames WHERE id = ?1", [id], |r| r.get::<_, String>(0)).optional()? else {
                    return Ok(());
                };
                let mut applied = kinds(&text);
                if !applied.contains(&zone) {
                    applied.push(zone);
                }
                if protected.iter().all(|p| *p == holder || applied.contains(p)) {
                    c.execute("DELETE FROM tag_renames WHERE id = ?1", [id])?;
                } else {
                    c.execute("UPDATE tag_renames SET applied = ?2 WHERE id = ?1", params![id, serde_json::to_string(&applied).unwrap_or_default()])?;
                }
                Ok(())
            });
        }
        Ok(())
    }

    /// Follows every pending rename of the open zones. Returns how many were applied.
    pub fn follow_tag_renames(&self, open: &[ZoneKind]) -> u64 {
        let mut done = 0;
        for zone in open.iter().copied().filter(|z| *z != ZoneKind::Public) {
            for pending in self.pending_tag_renames(zone, open) {
                if self.settle_tag_rename(zone, &pending.id, true, open).is_ok() {
                    done += 1;
                }
            }
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Layout;

    fn setup() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open_with(dir.path(), Box::new(crate::InProcessDecoder)).unwrap();
        let layout = Layout::new(dir.path());
        for kind in [ZoneKind::Private, ZoneKind::Hidden] {
            ZoneRegistry::load(&layout).unwrap().add(&layout, kind).unwrap();
            library.open_zone(kind, &[kind.number() + 1; 32]).unwrap();
        }
        // "contracts" exists in both protected zones, and in Public.
        for zone in [ZoneKind::Public, ZoneKind::Private, ZoneKind::Hidden] {
            library.with_index(zone, |c| Library::create_tag_in(c, "contracts").map(|_| ())).unwrap();
        }
        (dir, library)
    }

    fn names(library: &Library, zone: ZoneKind) -> Vec<String> {
        library
            .with_index(zone, |c| {
                Ok(c.prepare("SELECT name FROM tags ORDER BY name")
                    .unwrap()
                    .query_map([], |r| r.get(0))
                    .unwrap()
                    .collect::<std::result::Result<_, _>>()
                    .unwrap())
            })
            .unwrap()
    }

    fn rows(library: &Library, zone: ZoneKind) -> i64 {
        library.with_index(zone, |c| Ok(c.query_row("SELECT COUNT(*) FROM tag_renames", [], |r| r.get(0)).unwrap())).unwrap()
    }

    #[test]
    fn a_rename_made_while_a_zone_is_locked_is_followed_when_it_opens_and_then_forgotten() {
        let (_dir, library) = setup();
        library.close_zone(ZoneKind::Hidden);
        let open = [ZoneKind::Private];
        library.rename_tag_across("contracts", "agreements", &open).unwrap();
        assert_eq!(names(&library, ZoneKind::Public), ["agreements"]);
        assert_eq!(names(&library, ZoneKind::Private), ["agreements"]);
        assert_eq!(rows(&library, ZoneKind::Private), 1, "the open zone that had the tag keeps a note");
        assert_eq!(rows(&library, ZoneKind::Public), 0, "the Public index never gets one");

        library.open_zone(ZoneKind::Hidden, &[ZoneKind::Hidden.number() + 1; 32]).unwrap();
        let both = [ZoneKind::Private, ZoneKind::Hidden];
        let pending = library.pending_tag_renames_across(&both);
        assert_eq!(pending, [PendingRename { id: pending[0].id.clone(), old: "contracts".into(), new: "agreements".into(), zone: ZoneKind::Hidden }]);
        assert_eq!(library.follow_tag_renames(&both), 1);
        assert_eq!(names(&library, ZoneKind::Hidden), ["agreements"]);
        assert_eq!(rows(&library, ZoneKind::Private), 0, "every zone followed, so the note is gone");
        assert!(library.pending_tag_renames_across(&both).is_empty());
    }

    #[test]
    fn keeping_it_apart_leaves_the_old_name_and_is_not_asked_again() {
        let (_dir, library) = setup();
        library.close_zone(ZoneKind::Hidden);
        library.rename_tag_across("contracts", "agreements", &[ZoneKind::Private]).unwrap();
        library.open_zone(ZoneKind::Hidden, &[ZoneKind::Hidden.number() + 1; 32]).unwrap();
        let both = [ZoneKind::Private, ZoneKind::Hidden];
        let id = library.pending_tag_renames_across(&both)[0].id.clone();
        library.settle_tag_rename(ZoneKind::Hidden, &id, false, &both).unwrap();
        assert_eq!(names(&library, ZoneKind::Hidden), ["contracts"]);
        assert!(library.pending_tag_renames_across(&both).is_empty());
        assert_eq!(rows(&library, ZoneKind::Private), 0);
    }

    #[test]
    fn a_note_only_reaches_a_zone_that_has_the_old_tag_and_leaves_no_note_when_everything_is_open() {
        let (_dir, library) = setup();
        // With every zone open nothing is pending, so nothing is kept.
        library.rename_tag_across("contracts", "agreements", &[ZoneKind::Private, ZoneKind::Hidden]).unwrap();
        assert_eq!((rows(&library, ZoneKind::Private), rows(&library, ZoneKind::Hidden)), (0, 0));
        // A zone that has no such tag has nothing to follow.
        library.with_index(ZoneKind::Hidden, |c| Library::rename_tag_in(c, "agreements", "other")).unwrap();
        library.close_zone(ZoneKind::Hidden);
        library.rename_tag_across("agreements", "deals", &[ZoneKind::Private]).unwrap();
        library.open_zone(ZoneKind::Hidden, &[ZoneKind::Hidden.number() + 1; 32]).unwrap();
        assert!(library.pending_tag_renames_across(&[ZoneKind::Private, ZoneKind::Hidden]).is_empty());
        assert_eq!(names(&library, ZoneKind::Hidden), ["other"]);
    }
}
