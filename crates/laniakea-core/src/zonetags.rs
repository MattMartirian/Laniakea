//! Tags on the items of protected zones (docs/protected-zones.md step 10, docs/tags.md part 2).
//!
//! A zone's tags live in its own encrypted index, next to its items. Nothing about them reaches the Public
//! index. The caller says which zones it may touch; what is listed together is only merged in memory.

use std::collections::HashMap;

use crate::error::Result;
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
        Ok(orphans)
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
            for tag in tags {
                let key = tag.name.to_lowercase();
                match merged.get_mut(&key) {
                    Some(have) => {
                        have.count += tag.count;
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
        library.untag_items_across(&[zone_id.clone()], "secret-tag", &open).unwrap();
        let merged = library.list_all_tags_across(&open).unwrap();
        let shared = merged.iter().find(|t| t.name == "shared").unwrap();
        assert_eq!(shared.count, 2);
        assert_eq!(merged.iter().find(|t| t.name == "secret-tag").unwrap().count, 1);

        // A session without the zone cannot tag its item, and does not see its tags either.
        assert_eq!(library.tag_items_across(&[zone_id], &["nope".into()], &[]).unwrap(), 0);
        assert!(library.list_all_tags_across(&[]).unwrap().iter().all(|t| t.count <= 1));
        library.close_zone(ZoneKind::Private);
        assert_eq!(library.list_all_tags_across(&open).unwrap().len(), 2, "a closed zone adds nothing");
    }
}
