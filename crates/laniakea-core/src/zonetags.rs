//! Tags on the items of protected zones (docs/protected-zones.md step 10, docs/tags.md part 2).
//!
//! A zone's tags live in its own encrypted index, next to its items. Nothing about them reaches the Public
//! index. The caller says which zones it may touch; what is listed together is only merged in memory.

use std::collections::HashMap;

use crate::error::{Error, Result};
use crate::ids;
use crate::library::Library;
use crate::model::{TagInfo, ZoneKind};
use crate::tags::check_tag_name;

impl Library {
    /// Splits item ids by the zone that holds each, dropping those of zones `open` does not include.
    fn items_by_zone(&self, item_ids: &[String], open: &[ZoneKind]) -> Vec<(ZoneKind, Vec<String>)> {
        let mut groups: Vec<(ZoneKind, Vec<String>)> = Vec::new();
        for id in item_ids.iter().filter(|id| ids::is_valid_id(id)) {
            let zone = self.zone_of_item(id);
            if zone != ZoneKind::Public && !open.contains(&zone) {
                continue;
            }
            match groups.iter_mut().find(|(z, _)| *z == zone) {
                Some((_, list)) => list.push(id.clone()),
                None => groups.push((zone, vec![id.clone()])),
            }
        }
        groups
    }

    /// Gives `tags` to items of Public and of the open zones. Returns how many items now carry them.
    pub fn tag_items_across(&self, item_ids: &[String], tags: &[String], open: &[ZoneKind]) -> Result<u64> {
        let names: Vec<String> = tags.iter().map(|t| check_tag_name(t)).collect::<Result<_>>()?;
        let mut touched = 0;
        for (zone, group) in self.items_by_zone(item_ids, open) {
            touched += Self::not_there(self.with_index(zone, |conn| Self::tag_items_in(conn, &group, &names)))?;
        }
        self.settle_file_vaults();
        Ok(touched)
    }

    /// Takes `tag` off items of Public and of the open zones. The orphan question is only asked for Public's
    /// tags; a zone's tags with no files stay until a later step lets the user manage them.
    pub fn untag_items_across(&self, item_ids: &[String], tag: &str, open: &[ZoneKind]) -> Result<Vec<String>> {
        let name = check_tag_name(tag)?;
        let mut orphans = Vec::new();
        for (zone, group) in self.items_by_zone(item_ids, open) {
            if zone == ZoneKind::Public {
                orphans = self.untag_items(&group, &name)?;
            } else {
                Self::not_there(self.with_index(zone, |conn| Self::untag_items_in(conn, &group, &name)))?;
            }
        }
        self.settle_file_vaults();
        Ok(orphans)
    }

    /// The zones whose tags a call may touch: Public first, then each open protected zone.
    fn tag_sources(open: &[ZoneKind]) -> Vec<ZoneKind> {
        let mut sources = vec![ZoneKind::Public];
        sources.extend(open.iter().copied().filter(|z| *z != ZoneKind::Public));
        sources
    }

    /// Renames a tag in Public and in every open zone that has it, so the name stays in step. A zone that is
    /// locked keeps its old name until a later step reconciles it on unlock.
    pub fn rename_tag_across(&self, old: &str, new: &str, open: &[ZoneKind]) -> Result<TagInfo> {
        let (old, new) = (check_tag_name(old)?, check_tag_name(new)?);
        // Which open protected zones hold the tag now, so one of them can keep the rename for a locked zone.
        let holders = self.zones_with_tag(&old, open);
        let mut found = false;
        for zone in Self::tag_sources(open) {
            match self.with_index(zone, |c| Self::rename_tag_in(c, &old, &new)) {
                Ok(_) => found = true,
                Err(Error::NotFound) => {}
                Err(other) => return Err(other),
            }
        }
        if !found {
            return Err(Error::NotFound);
        }
        self.settle_file_vaults();
        self.record_tag_rename(&old, &new, &holders, open);
        let all = self.list_all_tags_across(open)?;
        all.into_iter().find(|t| t.name.eq_ignore_ascii_case(&new)).ok_or(Error::NotFound)
    }

    /// Removes a tag from every file of Public and of the open zones, and from their lists.
    pub fn delete_tag_across(&self, name: &str, open: &[ZoneKind]) -> Result<()> {
        let name = check_tag_name(name)?;
        for zone in Self::tag_sources(open) {
            match self.with_index(zone, |c| Self::delete_tag_in(c, &name)) {
                Ok(()) | Err(Error::NotFound) => {}
                Err(other) => return Err(other),
            }
        }
        self.settle_file_vaults();
        Ok(())
    }

    /// Sets a tag's colour wherever it exists among Public and the open zones.
    pub fn set_tag_color_across(&self, name: &str, color: Option<&str>, open: &[ZoneKind]) -> Result<()> {
        let name = check_tag_name(name)?;
        let mut found = false;
        for zone in Self::tag_sources(open) {
            match self.with_index(zone, |c| Self::set_tag_color_in(c, &name, color)) {
                Ok(()) => found = true,
                Err(Error::NotFound) => {}
                Err(other) => return Err(other),
            }
        }
        if found { Ok(()) } else { Err(Error::NotFound) }
    }

    /// Tags with no files left in Public or in the open zones, one entry per name.
    pub fn orphan_tags_across(&self, open: &[ZoneKind]) -> Result<Vec<String>> {
        let mut names: Vec<String> = Vec::new();
        for zone in Self::tag_sources(open) {
            for name in self.with_index(zone, Self::orphan_tags_in)? {
                if !names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
                    names.push(name);
                }
            }
        }
        names.sort_by_key(|n| n.to_lowercase());
        Ok(names)
    }

    /// The user chose to keep an empty tag: it is not asked about again, in any open index that has it.
    pub fn keep_tag_across(&self, name: &str, open: &[ZoneKind]) -> Result<()> {
        let name = check_tag_name(name)?;
        for zone in Self::tag_sources(open) {
            self.with_index(zone, |c| Self::keep_tag_in(c, &name))?;
        }
        Ok(())
    }

    /// Names in Public and the open zones that look like a mistyped `name`.
    pub fn similar_tags_across(&self, name: &str, open: &[ZoneKind]) -> Result<Vec<String>> {
        let name = check_tag_name(name)?;
        let mut all: Vec<String> = Vec::new();
        for zone in Self::tag_sources(open) {
            all.extend(self.with_index(zone, |c| Ok(Self::all_tags_in(c)?.into_iter().map(|t| t.name).collect::<Vec<_>>()))?);
        }
        let mut found = Self::similar_among(&name, all);
        found.sort_by_key(|n| n.to_lowercase());
        found.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        Ok(found)
    }

    /// Makes a tag that exists in several open indexes look the same everywhere: the colour of the most
    /// recently changed copy wins (docs/tags.md). Run after a zone opens, so what was recoloured while it was
    /// locked catches up. Returns how many tags changed. It only writes to indexes that are open.
    pub fn unify_tag_colors(&self, open: &[ZoneKind]) -> Result<u64> {
        let mut seen: HashMap<String, Vec<(ZoneKind, Option<String>, i64)>> = HashMap::new();
        for zone in Self::tag_sources(open) {
            let Ok(rows) = self.with_index(zone, |c| {
                let mut stmt = c.prepare("SELECT name, color, updated FROM tags")?;
                Ok(stmt
                    .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, i64>(2)?)))?
                    .collect::<rusqlite::Result<Vec<_>>>()?)
            }) else {
                continue;
            };
            for (name, color, updated) in rows {
                seen.entry(name.to_lowercase()).or_default().push((zone, color, updated));
            }
        }
        let mut changed = 0;
        for (name, copies) in seen {
            let Some(newest) = copies.iter().max_by_key(|(_, _, updated)| *updated) else { continue };
            let color = newest.1.clone();
            for (zone, have, _) in &copies {
                if *have != color {
                    self.with_index(*zone, |c| Self::set_tag_color_in(c, &name, color.as_deref()))?;
                    changed += 1;
                }
            }
        }
        Ok(changed)
    }

    /// Puts a tag in one zone's index (`present`), empty and with its colour, or takes it out of it. Only
    /// Public and the open zones can be named: a locked zone is never read or written. A tag that still has
    /// files in the zone cannot be taken out of it; that would unlabel them.
    pub fn set_tag_zone_across(&self, name: &str, zone: ZoneKind, present: bool, open: &[ZoneKind]) -> Result<()> {
        let name = check_tag_name(name)?;
        if !Self::tag_sources(open).contains(&zone) {
            return Err(Error::NotFound);
        }
        let color = self.list_all_tags_across(open)?.into_iter().find(|t| t.name.eq_ignore_ascii_case(&name)).and_then(|t| t.color);
        if present {
            return self.with_index(zone, |c| {
                Self::create_tag_in(c, &name)?;
                if color.is_some() {
                    Self::set_tag_color_in(c, &name, color.as_deref())?;
                }
                Ok(())
            });
        }
        self.with_index(zone, |c| {
            let have = Self::all_tags_in(c)?.into_iter().find(|t| t.name.eq_ignore_ascii_case(&name));
            match have {
                None => Ok(()),
                Some(t) if t.count > 0 => Err(Error::InvalidRequest),
                Some(_) => Self::delete_tag_in(c, &name),
            }
        })
    }

    /// How many of `item_ids` carry each tag, for the items of Public and of the open zones: what a bulk tag
    /// panel needs to show "in all, in some, in none". Returns the items counted and `(tag, items)` pairs, one
    /// per name. Items of a closed zone are not counted and their tags are not read.
    pub fn tag_counts_across(&self, item_ids: &[String], open: &[ZoneKind]) -> Result<(u64, Vec<(String, u64)>)> {
        let mut total = 0;
        let mut merged: HashMap<String, (String, u64)> = HashMap::new();
        for (zone, group) in self.items_by_zone(item_ids, open) {
            let rows = Self::not_there(self.with_index(zone, |conn| {
                let mut stmt = conn.prepare("SELECT t.name, COUNT(*) FROM item_tags it JOIN tags t ON t.id = it.tag_id WHERE it.item_id = ?1 GROUP BY t.id")?;
                let mut found = Vec::new();
                let mut present = conn.prepare("SELECT 1 FROM items WHERE id = ?1")?;
                for id in &group {
                    if !present.exists([id])? {
                        continue;
                    }
                    found.push((None, 1u64));
                    for row in stmt.query_map([id], |r| r.get::<_, String>(0))? {
                        found.push((Some(row?), 1));
                    }
                }
                Ok(found)
            }))?;
            for (name, n) in rows {
                match name {
                    None => total += n,
                    Some(name) => merged.entry(name.to_lowercase()).or_insert((name, 0)).1 += n,
                }
            }
        }
        let mut counts: Vec<(String, u64)> = merged.into_values().collect();
        counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
        Ok((total, counts))
    }

    /// The ones of `item_ids` that carry `tag` (`has`) or lack it (`!has`), among the items of Public and of the
    /// open zones. A bulk change asks this first, so that undoing it touches exactly the items it changed.
    pub fn items_with_tag_across(&self, item_ids: &[String], tag: &str, has: bool, open: &[ZoneKind]) -> Result<Vec<String>> {
        let name = check_tag_name(tag)?;
        let mut out = Vec::new();
        for (zone, group) in self.items_by_zone(item_ids, open) {
            let found = Self::not_there(self.with_index(zone, |conn| {
                let mut present = conn.prepare("SELECT 1 FROM items WHERE id = ?1")?;
                let mut carries =
                    conn.prepare("SELECT 1 FROM item_tags it JOIN tags t ON t.id = it.tag_id WHERE it.item_id = ?1 AND t.name = ?2 COLLATE NOCASE")?;
                let mut hit = Vec::new();
                for id in &group {
                    if present.exists([id])? && carries.exists(rusqlite::params![id, name])? == has {
                        hit.push(id.clone());
                    }
                }
                Ok(hit)
            }))?;
            out.extend(found);
        }
        Ok(out)
    }

    /// Every tag of Public and of the open zones, one entry per name, most used first. A tag that exists in
    /// several keeps Public's colour (else the first zone's) and the sum of its files.
    pub fn list_all_tags_across(&self, open: &[ZoneKind]) -> Result<Vec<TagInfo>> {
        let mut merged: HashMap<String, TagInfo> = HashMap::new();
        let mut order: Vec<String> = Vec::new();
        let mut sources = vec![ZoneKind::Public];
        sources.extend(open.iter().copied().filter(|z| *z != ZoneKind::Public));
        for zone in sources {
            let Ok(tags) = self.with_index(zone, Self::all_tags_in) else { continue };
            for mut tag in tags {
                tag.zones = vec![self.shown_zone(zone)];
                let key = tag.name.to_lowercase();
                match merged.get_mut(&key) {
                    Some(have) => {
                        have.count += tag.count;
                        if !have.zones.contains(&tag.zones[0]) {
                            have.zones.push(tag.zones[0]);
                        }
                        if have.color.is_none() {
                            have.color = tag.color;
                        }
                    }
                    None => {
                        order.push(key.clone());
                        merged.insert(key, tag);
                    }
                }
            }
        }
        let mut out: Vec<TagInfo> = order.into_iter().filter_map(|k| merged.remove(&k)).collect();
        out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Layout;
    use crate::model::ImportMode;
    use crate::sealer::testing::FakeSealer;
    use crate::zones::ZoneRegistry;
    use std::sync::Mutex;

    fn png() -> Vec<u8> {
        let mut bytes = Vec::new();
        image::DynamicImage::new_rgb8(4, 3).write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
        bytes
    }

    #[test]
    fn a_zone_item_is_tagged_inside_its_zone_and_the_tag_never_reaches_public() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open_with(dir.path(), Box::new(crate::InProcessDecoder)).unwrap();
        let layout = Layout::new(dir.path());
        ZoneRegistry::load(&layout).unwrap().add(&layout, ZoneKind::Private).unwrap();
        library.open_zone(ZoneKind::Private, &[1; 32]).unwrap();
        let (a, b) = (dir.path().join("a.png"), dir.path().join("b.png"));
        std::fs::write(&a, png()).unwrap();
        std::fs::write(&b, png()).unwrap();
        library.import(crate::PUBLIC_ROOT, &[&b], ImportMode::Copy).unwrap();
        let sealer = FakeSealer(Mutex::new(0));
        library.import_to_zone(ZoneKind::Private, crate::PRIVATE_ROOT, &[&a], ImportMode::Copy, &sealer).unwrap();
        let public_id: String = library.db().query_row("SELECT id FROM items", [], |r| r.get(0)).unwrap();
        let zone_id: String = library.with_zone(ZoneKind::Private, |c| Ok(c.query_row("SELECT id FROM items", [], |r| r.get(0)).unwrap())).unwrap();
        let open = [ZoneKind::Private];
        let both = vec![public_id.clone(), zone_id.clone()];

        assert_eq!(library.tag_items_across(&both, &["secret-tag".into(), "shared".into()], &open).unwrap(), 2);
        let public_tags: Vec<String> = library.list_all_tags().unwrap().into_iter().map(|t| t.name).collect();
        assert_eq!(public_tags.len(), 2, "Public gets its own copy of a tag only for its own item");
        // Only the zone's item carries the zone-only tags in its index; the merged list counts both.
        library.untag_items_across(std::slice::from_ref(&zone_id), "secret-tag", &open).unwrap();
        let merged = library.list_all_tags_across(&open).unwrap();
        let shared = merged.iter().find(|t| t.name == "shared").unwrap();
        assert_eq!(shared.count, 2);
        assert_eq!(merged.iter().find(|t| t.name == "secret-tag").unwrap().count, 1);

        // The bulk panel counts, per tag, how many of the chosen items carry it.
        library.tag_items_across(std::slice::from_ref(&public_id), &["only-public".into()], &open).unwrap();
        let (total, counts) = library.tag_counts_across(&both, &open).unwrap();
        assert_eq!(total, 2);
        assert_eq!(counts.iter().find(|c| c.0 == "shared").unwrap().1, 2);
        assert_eq!(counts.iter().find(|c| c.0 == "only-public").unwrap().1, 1);
        let lacking = library.items_with_tag_across(&both, "only-public", false, &open).unwrap();
        assert_eq!(lacking, vec![zone_id.clone()]);
        assert_eq!(library.items_with_tag_across(&both, "only-public", true, &open).unwrap(), vec![public_id.clone()]);
        // With the zone locked its item is not counted and its tags are not read.
        let (total, counts) = library.tag_counts_across(&both, &[]).unwrap();
        assert_eq!(total, 1);
        assert!(counts.iter().all(|c| c.1 == 1), "only the Public item is read");

        // A session without the zone cannot tag its item, and does not see its tags either.
        assert_eq!(library.tag_items_across(&[zone_id], &["nope".into()], &[]).unwrap(), 0);
        assert!(library.list_all_tags_across(&[]).unwrap().iter().all(|t| t.count <= 1));
        library.close_zone(ZoneKind::Private);
        assert_eq!(library.list_all_tags_across(&open).unwrap().len(), 3, "a closed zone adds nothing");
    }
}

#[cfg(test)]
mod manage_tests {
    use super::*;
    use crate::layout::Layout;
    use crate::model::ImportMode;
    use crate::sealer::testing::FakeSealer;
    use crate::zones::ZoneRegistry;
    use std::sync::Mutex;

    #[test]
    fn renaming_deleting_and_colouring_follow_the_tag_into_every_open_zone() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open_with(dir.path(), Box::new(crate::InProcessDecoder)).unwrap();
        let layout = Layout::new(dir.path());
        ZoneRegistry::load(&layout).unwrap().add(&layout, ZoneKind::Private).unwrap();
        library.open_zone(ZoneKind::Private, &[1; 32]).unwrap();
        let mut bytes = Vec::new();
        image::DynamicImage::new_rgb8(4, 3).write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
        let src = dir.path().join("a.png");
        std::fs::write(&src, &bytes).unwrap();
        library.import_to_zone(ZoneKind::Private, crate::PRIVATE_ROOT, &[&src], ImportMode::Copy, &FakeSealer(Mutex::new(0))).unwrap();
        let id: String = library.with_zone(ZoneKind::Private, |c| Ok(c.query_row("SELECT id FROM items", [], |r| r.get(0)).unwrap())).unwrap();
        let open = [ZoneKind::Private];
        library.tag_items_across(std::slice::from_ref(&id), &["contratos".into()], &open).unwrap();

        library.set_tag_color_across("contratos", Some("#aabbcc"), &open).unwrap();
        let renamed = library.rename_tag_across("contratos", "contratos_2026", &open).unwrap();
        assert_eq!((renamed.name.as_str(), renamed.count, renamed.color.as_deref()), ("contratos_2026", 1, Some("#aabbcc")));
        assert_eq!(library.similar_tags_across("contrato_2026", &open).unwrap(), vec!["contratos_2026".to_string()]);
        assert!(library.similar_tags_across("contrato_2026", &[]).unwrap().is_empty(), "a zone that is not open is not consulted");

        // Closed zone: the call cannot reach it, and does not say it exists.
        assert!(matches!(library.rename_tag_across("contratos_2026", "x", &[]), Err(Error::NotFound)));
        library.untag_items_across(&[id], "contratos_2026", &open).unwrap();
        assert_eq!(library.orphan_tags_across(&open).unwrap(), vec!["contratos_2026".to_string()]);
        assert!(library.orphan_tags_across(&[]).unwrap().is_empty());
        library.keep_tag_across("contratos_2026", &open).unwrap();
        assert!(library.orphan_tags_across(&open).unwrap().is_empty());
        library.delete_tag_across("contratos_2026", &open).unwrap();
        assert!(library.list_all_tags_across(&open).unwrap().is_empty());
    }

    #[test]
    fn a_tag_can_be_sent_to_and_taken_from_an_open_zone_but_never_a_locked_one() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open_with(dir.path(), Box::new(crate::InProcessDecoder)).unwrap();
        let layout = Layout::new(dir.path());
        ZoneRegistry::load(&layout).unwrap().add(&layout, ZoneKind::Private).unwrap();
        library.open_zone(ZoneKind::Private, &[1; 32]).unwrap();
        let open = [ZoneKind::Private];
        library.with_zone(ZoneKind::Private, |c| Library::create_tag_in(c, "secret")).unwrap();
        library.set_tag_color_across("secret", Some("#112233"), &open).unwrap();

        library.set_tag_zone_across("secret", ZoneKind::Public, true, &open).unwrap();
        let tag = library.list_all_tags_across(&open).unwrap().into_iter().find(|t| t.name == "secret").unwrap();
        assert_eq!(tag.zones, vec![ZoneKind::Public, ZoneKind::Private]);
        assert_eq!(library.list_all_tags().unwrap()[0].color.as_deref(), Some("#112233"), "the colour travels with it");

        library.set_tag_zone_across("secret", ZoneKind::Private, false, &open).unwrap();
        assert_eq!(library.list_all_tags_across(&open).unwrap()[0].zones, vec![ZoneKind::Public]);

        // A locked zone is neither read nor written, and does not say whether it exists.
        assert!(matches!(library.set_tag_zone_across("secret", ZoneKind::Private, true, &[]), Err(Error::NotFound)));
        assert!(matches!(library.set_tag_zone_across("secret", ZoneKind::Hidden, true, &open), Err(Error::NotFound)));
    }

    #[test]
    fn a_tag_recoloured_while_a_zone_was_locked_catches_up_when_it_opens() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open_with(dir.path(), Box::new(crate::InProcessDecoder)).unwrap();
        let layout = Layout::new(dir.path());
        ZoneRegistry::load(&layout).unwrap().add(&layout, ZoneKind::Private).unwrap();
        library.open_zone(ZoneKind::Private, &[1; 32]).unwrap();
        library.create_tag("trabajo").unwrap();
        library.with_zone(ZoneKind::Private, |c| Library::create_tag_in(c, "trabajo")).unwrap();
        library.set_tag_color("trabajo", Some("#112233")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        library.with_zone(ZoneKind::Private, |c| Library::set_tag_color_in(c, "trabajo", Some("#445566"))).unwrap();
        assert_eq!(library.unify_tag_colors(&[ZoneKind::Private]).unwrap(), 1);
        assert_eq!(library.list_all_tags().unwrap()[0].color.as_deref(), Some("#445566"), "the later change reached Public");
        assert_eq!(library.unify_tag_colors(&[ZoneKind::Private]).unwrap(), 0);
        assert_eq!(library.unify_tag_colors(&[]).unwrap(), 0);
    }
}
