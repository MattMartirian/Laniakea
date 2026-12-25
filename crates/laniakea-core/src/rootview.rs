//! The root view across zones: Public and every protected zone the caller has open, listed together.
//!
//! Each zone keeps its own index, so a page is built by asking each source for its own matches and merging
//! them here, in memory and per request. Nothing about a zone is copied into the Public index or any shared
//! cache (INV-S1, S5). With no zone open, or none holding a match, this is exactly the Public listing.

use std::cmp::Ordering;
use std::collections::HashMap;

use crate::error::Result;
use crate::library::{Library, ROOT};
use crate::model::{Item, ItemPage, ItemQuery, SortKey, TagCount, ZoneKind};
use crate::query::shuffle_key;

fn order(sort: SortKey, seed: u64, a: &Item, b: &Item) -> Ordering {
    let by = match sort {
        SortKey::Newest => b.modified.cmp(&a.modified),
        SortKey::Oldest => a.modified.cmp(&b.modified),
        SortKey::Name => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
        SortKey::Size => b.size.cmp(&a.size),
        // Each zone has its own manual order: Public's comes first, then each zone's, in the order given.
        SortKey::Manual => Ordering::Equal,
        // Same key as the SQL ordering, so each zone's page and the merge of them agree.
        SortKey::Shuffle => shuffle_key(&a.id, seed).cmp(&shuffle_key(&b.id, seed)),
    };
    by.then_with(|| a.id.cmp(&b.id))
}

impl Library {
    /// Whether `query` asks for the root, which is the only view that spans zones.
    fn spans_zones(query: &ItemQuery, zones: &[ZoneKind]) -> bool {
        query.folder_id == ROOT && zones.iter().any(|z| *z != ZoneKind::Public)
    }

    /// Everything in the root view, in order: Public first, then each open zone. `want` bounds how many of
    /// the first matches are needed from each source.
    fn root_sources(&self, query: &ItemQuery, zones: &[ZoneKind], want: u64) -> Result<(Vec<Item>, u64, u64)> {
        let mut sources = vec![ZoneKind::Public];
        for zone in zones {
            if *zone != ZoneKind::Public && !sources.contains(zone) {
                sources.push(*zone);
            }
        }
        let mut merged: Vec<Item> = Vec::new();
        let (mut total, mut zone_total) = (0, 0);
        for zone in sources {
            // A zone that closed since the caller looked contributes nothing rather than failing the view.
            let Ok(page) = self.with_index(zone, |conn| Self::list_items_in(conn, self, query, 0, want)) else { continue };
            total += page.total;
            if zone != ZoneKind::Public {
                zone_total += page.total;
            }
            merged.extend(page.items.into_iter().map(|mut item| {
                item.zone = zone;
                item
            }));
        }
        if query.sort != SortKey::Manual {
            merged.sort_by(|a, b| order(query.sort, query.seed, a, b));
        }
        Ok((merged, total, zone_total))
    }

    /// Like [`Library::list_items`], and at the root also lists what `zones` hold.
    pub fn list_items_across(&self, query: &ItemQuery, zones: &[ZoneKind], offset: u64, limit: u64) -> Result<ItemPage> {
        if !Self::spans_zones(query, zones) {
            return self.list_items(query, offset, limit);
        }
        let limit = limit.min(1000);
        let (items, total, zone_total) = self.root_sources(query, zones, offset.saturating_add(limit))?;
        if zone_total == 0 {
            return self.list_items(query, offset, limit);
        }
        let items = items.into_iter().skip(offset as usize).take(limit as usize).collect();
        Ok(ItemPage { items, total })
    }

    /// Ids of every match in the root view, in the order [`Library::list_items_across`] pages them.
    pub fn list_item_ids_across(&self, query: &ItemQuery, zones: &[ZoneKind]) -> Result<Vec<String>> {
        if !Self::spans_zones(query, zones) {
            return self.list_item_ids(query);
        }
        let (items, _, zone_total) = self.root_sources(query, zones, u64::MAX)?;
        if zone_total == 0 {
            return self.list_item_ids(query);
        }
        Ok(items.into_iter().map(|i| i.id).collect())
    }

    /// Height over width of every match in the root view, in the same order.
    pub fn list_shapes_across(&self, query: &ItemQuery, zones: &[ZoneKind]) -> Result<Vec<f32>> {
        if !Self::spans_zones(query, zones) {
            return self.list_shapes(query);
        }
        let (items, _, zone_total) = self.root_sources(query, zones, u64::MAX)?;
        if zone_total == 0 {
            return self.list_shapes(query);
        }
        Ok(items.into_iter().map(|i| if i.width > 0 { i.height as f32 / i.width as f32 } else { 1.0 }).collect())
    }

    /// Tags in use at the root, counting what the open `zones` hold too.
    pub fn list_tags_across(&self, folder_id: &str, zones: &[ZoneKind]) -> Result<Vec<TagCount>> {
        let mut tags = self.list_tags(folder_id)?;
        if folder_id != ROOT {
            return Ok(tags);
        }
        let mut counts: HashMap<String, u64> = tags.drain(..).map(|t| (t.tag, t.count)).collect();
        for zone in zones.iter().copied().filter(|z| *z != ZoneKind::Public) {
            let Ok(found) = self.list_tags(crate::ids::root_of(zone)) else { continue };
            for tag in found {
                *counts.entry(tag.tag).or_default() += tag.count;
            }
        }
        let mut tags: Vec<TagCount> = counts.into_iter().map(|(tag, count)| TagCount { tag, count }).collect();
        tags.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.tag.cmp(&b.tag)));
        Ok(tags)
    }
}
