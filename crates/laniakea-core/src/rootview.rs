//! Views across zones: at the root, Public and every protected zone the caller has open, listed together; in a folder,
//! what is under it, in the open folders with a password of their own too.
//!
//! Each zone keeps its own index, so a page is built by asking each source for its own matches and merging
//! them here, in memory and per request. Nothing about a zone is copied into the Public index or any shared
//! cache (INV-S1, S5). With no zone open, or none holding a match, this is exactly the listing of one index.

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
    /// The indexes a view is made of, each with the folder to look in: at the root, Public and what is open in `zones`.
    /// A folder is only in its own, but one that also lists what is under it reaches the open folders below that have a
    /// password of their own.
    fn sources(&self, folder: &str, deep: bool, zones: &[ZoneKind]) -> Vec<(ZoneKind, String)> {
        if folder == ROOT {
            let mut sources = vec![ZoneKind::Public];
            for zone in zones {
                if !sources.contains(zone) {
                    sources.push(*zone);
                }
            }
            return sources.into_iter().map(|zone| (zone, ROOT.to_owned())).collect();
        }
        let mut sources = vec![(self.zone_of_folder(folder), folder.to_owned())];
        let mut at = 0;
        while deep && at < sources.len() {
            let (zone, folder) = sources[at].clone();
            // The one just looked in is not below itself.
            let below = self.vaults_under(zone, &folder).into_iter().filter(|own| own.to_string() != folder);
            sources.extend(below.map(|own| (ZoneKind::Vault(own), own.to_string())).filter(|(zone, _)| zones.contains(zone)));
            at += 1;
        }
        sources
    }

    fn sources_of(&self, query: &ItemQuery, zones: &[ZoneKind]) -> Vec<(ZoneKind, String)> {
        let filtering = !query.text.trim().is_empty() || !query.tags.is_empty() || !query.any_tags.is_empty();
        self.sources(&query.folder_id, query.deep || filtering, zones)
    }

    /// Everything in a view of several indexes, in order: the first one's, then each of the others'. `want` bounds how
    /// many of the first matches are needed from each. Also says how many matched in all, and in the others.
    fn merged(&self, query: &ItemQuery, sources: &[(ZoneKind, String)], want: u64) -> Result<(Vec<Item>, u64, u64)> {
        let mut merged: Vec<Item> = Vec::new();
        let (mut total, mut in_others) = (0, 0);
        for (n, (zone, folder)) in sources.iter().enumerate() {
            let query = ItemQuery { folder_id: folder.clone(), ..query.clone() };
            // A zone that closed since the caller looked contributes nothing rather than failing the view.
            let Ok(page) = self.with_index(*zone, |conn| Self::list_items_in(conn, self, &query, 0, want)) else { continue };
            total += page.total;
            if n > 0 {
                in_others += page.total;
            }
            let shown = self.shown_zone(*zone);
            merged.extend(page.items.into_iter().map(|item| Item { zone: shown, sealed: *zone != ZoneKind::Public, ..item }));
        }
        if query.sort != SortKey::Manual {
            merged.sort_by(|a, b| order(query.sort, query.seed, a, b));
        }
        Ok((merged, total, in_others))
    }

    /// Like [`Library::list_items`], and also lists what the open `zones` hold, at the root or under the folder.
    pub fn list_items_across(&self, query: &ItemQuery, zones: &[ZoneKind], offset: u64, limit: u64) -> Result<ItemPage> {
        let sources = self.sources_of(query, zones);
        if sources.len() > 1 {
            let limit = limit.min(1000);
            let (items, total, in_others) = self.merged(query, &sources, offset.saturating_add(limit))?;
            if in_others > 0 {
                let items = items.into_iter().skip(offset as usize).take(limit as usize).collect();
                return Ok(ItemPage { items, total });
            }
        }
        self.list_items(query, offset, limit)
    }

    /// Ids of every match, in the order [`Library::list_items_across`] pages them.
    pub fn list_item_ids_across(&self, query: &ItemQuery, zones: &[ZoneKind]) -> Result<Vec<String>> {
        let sources = self.sources_of(query, zones);
        if sources.len() > 1 {
            let (items, _, in_others) = self.merged(query, &sources, u64::MAX)?;
            if in_others > 0 {
                return Ok(items.into_iter().map(|i| i.id).collect());
            }
        }
        self.list_item_ids(query)
    }

    /// Height over width of every match, in the same order.
    pub fn list_shapes_across(&self, query: &ItemQuery, zones: &[ZoneKind]) -> Result<Vec<f32>> {
        let sources = self.sources_of(query, zones);
        if sources.len() > 1 {
            let (items, _, in_others) = self.merged(query, &sources, u64::MAX)?;
            if in_others > 0 {
                return Ok(items.into_iter().map(|i| if i.width > 0 { i.height as f32 / i.width as f32 } else { 1.0 }).collect());
            }
        }
        self.list_shapes(query)
    }

    /// Tags in use at the root or under a folder, counting what the open `zones` hold too.
    pub fn list_tags_across(&self, folder_id: &str, zones: &[ZoneKind]) -> Result<Vec<TagCount>> {
        let mut counts: HashMap<String, u64> = self.list_tags(folder_id)?.into_iter().map(|t| (t.tag, t.count)).collect();
        for (zone, folder) in self.sources(folder_id, true, zones).into_iter().skip(1) {
            let start = if folder == ROOT { crate::ids::root_id(zone) } else { folder };
            for tag in self.list_tags(&start).unwrap_or_default() {
                *counts.entry(tag.tag).or_default() += tag.count;
            }
        }
        let mut tags: Vec<TagCount> = counts.into_iter().map(|(tag, count)| TagCount { tag, count }).collect();
        tags.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.tag.cmp(&b.tag)));
        Ok(tags)
    }
}
