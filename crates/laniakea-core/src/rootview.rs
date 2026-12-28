//! Views across zones: at the root, Public and every protected zone the caller has open, listed together; in a folder,
//! what is under it, in the open folders with a password of their own too. Files with one are listed where they are.
//!
//! Each zone keeps its own index, so a page is built by asking each source for its own matches and merging
//! them here, in memory and per request. Nothing about a zone is copied into the Public index or any shared
//! cache (INV-S1, S5). With no zone open, or none holding a match, this is exactly the listing of one index.

use std::cmp::Ordering;
use std::collections::HashMap;

use crate::error::Result;
use crate::filevault::FileVault;
use crate::library::{Library, ROOT};
use crate::model::{Item, ItemPage, ItemQuery, SortKey, TagCount, VaultId, ZoneKind};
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
    /// A folder is only in its own, with the open files in it that have a password of their own, but one that also lists
    /// what is under it reaches everything open below that has one.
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
        let zone = self.zone_of_folder(folder);
        let mut sources = vec![(zone, folder.to_owned())];
        let own = |id: VaultId| (ZoneKind::Vault(id), id.to_string());
        if !deep {
            sources.extend(self.file_vaults_in(zone, folder, false).into_iter().map(|file| own(file.id)).filter(|(zone, _)| zones.contains(zone)));
            return sources;
        }
        let mut at = 0;
        while at < sources.len() {
            let (zone, folder) = sources[at].clone();
            // The one just looked in is not below itself.
            let below = self.vaults_under(zone, &folder).into_iter().filter(|own| own.to_string() != folder);
            sources.extend(below.map(own).filter(|(zone, _)| zones.contains(zone)));
            at += 1;
        }
        sources
    }

    /// The files with a password of their own that are locked in some of those places, as they are listed.
    fn locked_files(&self, sources: &[(ZoneKind, String)], deep: bool, zones: &[ZoneKind]) -> Vec<(FileVault, Item)> {
        let mut found = Vec::new();
        for (zone, folder) in sources {
            let locked = self.file_vaults_in(*zone, folder, deep).into_iter().filter(|file| !zones.contains(&ZoneKind::Vault(file.id)));
            let locked: Vec<FileVault> = locked.collect();
            if !locked.is_empty() {
                let shown = self.shown_zone(*zone);
                found.extend(locked.into_iter().map(|file| {
                    let item = file.locked_item(shown);
                    (file, item)
                }));
            }
        }
        found
    }

    /// Everything in a view of several indexes, in order, and how many matched in all. The manual order has the first
    /// one's, then each of the others', and what is locked at the end. `want` bounds how many of the first matches are
    /// needed from each. `None` when all there is comes from the first, which can then be listed as it is.
    fn view(&self, query: &ItemQuery, zones: &[ZoneKind], want: u64) -> Result<Option<(Vec<Item>, u64)>> {
        let filtering = !query.text.trim().is_empty() || !query.tags.is_empty() || !query.any_tags.is_empty();
        let deep = query.deep || filtering;
        let sources = self.sources(&query.folder_id, deep, zones);
        // The root has nothing of its own.
        let locked = if query.folder_id == ROOT && !deep { Vec::new() } else { self.locked_files(&sources, deep, zones) };
        let locked: Vec<Item> = locked.into_iter().filter(|(file, _)| file.matches(query)).map(|(_, item)| item).collect();
        if sources.len() == 1 && locked.is_empty() {
            return Ok(None);
        }
        let mut merged: Vec<Item> = Vec::new();
        let (mut total, mut in_others) = (0, locked.len() as u64);
        for (n, (zone, folder)) in sources.iter().enumerate() {
            let query = ItemQuery { folder_id: folder.clone(), ..query.clone() };
            // A zone that closed since the caller looked contributes nothing rather than failing the view.
            let page = match self.with_index(*zone, |conn| Self::list_items_in(conn, self, &query, 0, want)) {
                Ok(page) => page,
                Err(err) if sources.len() == 1 => return Err(err),
                Err(_) => continue,
            };
            total += page.total;
            if n > 0 {
                in_others += page.total;
            }
            let shown = self.shown_zone(*zone);
            let file = if let ZoneKind::Vault(id) = zone { self.file_vault(*id) } else { None };
            merged.extend(page.items.into_iter().map(|item| {
                let mut item = Item { zone: shown, sealed: *zone != ZoneKind::Public, ..item };
                if let Some((_, file)) = &file {
                    file.mark(&mut item);
                }
                item
            }));
        }
        if in_others == 0 {
            return Ok(None);
        }
        total += locked.len() as u64;
        merged.extend(locked);
        if query.sort != SortKey::Manual {
            merged.sort_by(|a, b| order(query.sort, query.seed, a, b));
        }
        Ok(Some((merged, total)))
    }

    /// Like [`Library::list_items`], and also lists what the open `zones` hold, at the root or under the folder, and the
    /// files with a password of their own, open or not.
    pub fn list_items_across(&self, query: &ItemQuery, zones: &[ZoneKind], offset: u64, limit: u64) -> Result<ItemPage> {
        let limit = limit.min(1000);
        match self.view(query, zones, offset.saturating_add(limit))? {
            Some((items, total)) => Ok(ItemPage { items: items.into_iter().skip(offset as usize).take(limit as usize).collect(), total }),
            None => self.list_items(query, offset, limit),
        }
    }

    /// Ids of every match, in the order [`Library::list_items_across`] pages them.
    pub fn list_item_ids_across(&self, query: &ItemQuery, zones: &[ZoneKind]) -> Result<Vec<String>> {
        match self.view(query, zones, u64::MAX)? {
            Some((items, _)) => Ok(items.into_iter().map(|i| i.id).collect()),
            None => self.list_item_ids(query),
        }
    }

    /// Height over width of every match, in the same order.
    pub fn list_shapes_across(&self, query: &ItemQuery, zones: &[ZoneKind]) -> Result<Vec<f32>> {
        match self.view(query, zones, u64::MAX)? {
            Some((items, _)) => Ok(items.into_iter().map(|i| if i.width > 0 { i.height as f32 / i.width as f32 } else { 1.0 }).collect()),
            None => self.list_shapes(query),
        }
    }

    /// Tags in use at the root or under a folder, counting what the open `zones` hold too.
    pub fn list_tags_across(&self, folder_id: &str, zones: &[ZoneKind]) -> Result<Vec<TagCount>> {
        let mut counts: HashMap<String, u64> = self.list_tags(folder_id)?.into_iter().map(|t| (t.tag, t.count)).collect();
        let sources = self.sources(folder_id, true, zones);
        for (_, item) in self.locked_files(&sources, true, zones) {
            item.tags.into_iter().for_each(|tag| *counts.entry(tag).or_default() += 1);
        }
        for (zone, folder) in sources.into_iter().skip(1) {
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
