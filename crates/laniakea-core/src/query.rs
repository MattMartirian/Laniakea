//! Listing items: one folder's direct items, or its whole subtree when the
//! user filters by text or tags (GDD 7.1), or asks to look under it. Pages come straight from SQLite;
//! nothing is loaded whole into memory.

use rusqlite::types::Value;
use rusqlite::{Connection, Row, params_from_iter};

use crate::error::{Error, Result};
use crate::ids::PUBLIC_ROOT;
use crate::library::{Library, ROOT};
use crate::media;
use crate::model::{Item, ItemKind, ItemPage, ItemQuery, SortKey, TagCount, ZoneKind};

/// Separates tag names inside one SQL value; tags never contain it.
const TAG_SEP: char = '\u{1f}';

const ITEM_COLUMNS: &str = "i.id, i.title, i.file_name, i.kind, i.size, i.modified, i.width, i.height, i.missing,
    (SELECT group_concat(name, char(31)) FROM (SELECT t.name FROM item_tags it JOIN tags t ON t.id = it.tag_id
     WHERE it.item_id = i.id ORDER BY it.added, t.id)), i.folder_id, i.duration";

pub(crate) const SUBTREE: &str = "WITH RECURSIVE sub(id) AS (
    SELECT ?1 UNION ALL SELECT f.id FROM folders f JOIN sub ON f.parent_id = sub.id)";

fn escape_like(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('%');
    for c in text.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('%');
    out
}

/// `WITH` prefix, `WHERE` clause, `ORDER BY` terms and parameters for a query.
fn filter(lib: &Library, conn: &Connection, query: &ItemQuery) -> Result<(String, String, String, String, Vec<Value>)> {
    let text = query.text.trim();
    let filtering = !text.is_empty() || !query.tags.is_empty() || !query.any_tags.is_empty();
    let at_root = query.folder_id == ROOT;
    if !at_root {
        Library::require_folder(conn, &query.folder_id)?;
    }
    let mut params: Vec<Value> = Vec::new();
    let mut with = String::new();
    let mut clauses: Vec<String> = Vec::new();
    match (at_root, filtering) {
        // The root holds no items of its own, like any folder with only
        // subfolders. Looking under it, or filtering, reaches every row of
        // this index, which is the Public zone only: protected zones never
        // get here, open or not.
        (true, false) if !query.deep => clauses.push("0".into()),
        (true, _) => clauses.push("1".into()),
        (false, false) if !query.deep => {
            params.push(Value::Text(query.folder_id.clone()));
            clauses.push("i.folder_id = ?1".into());
        }
        (false, _) => {
            params.push(Value::Text(query.folder_id.clone()));
            with.push_str(SUBTREE);
            clauses.push("i.folder_id IN (SELECT id FROM sub)".into());
        }
    }
    if !text.is_empty() {
        params.push(Value::Text(escape_like(text)));
        let n = params.len();
        clauses.push(format!("(i.title LIKE ?{n} ESCAPE '\\' OR i.file_name LIKE ?{n} ESCAPE '\\')"));
    }
    for tag in &query.tags {
        params.push(Value::Text(crate::tags::normalize_tag(&tag.tag)));
        let n = params.len();
        let not = if tag.exclude { "NOT " } else { "" };
        clauses.push(format!(
            "{not}EXISTS (SELECT 1 FROM item_tags it JOIN tags t ON t.id = it.tag_id
             WHERE it.item_id = i.id AND t.name = ?{n} COLLATE NOCASE)"
        ));
    }
    if !query.any_tags.is_empty() {
        let marks: Vec<String> = query
            .any_tags
            .iter()
            .map(|tag| {
                params.push(Value::Text(crate::tags::normalize_tag(tag)));
                format!("?{}", params.len())
            })
            .collect();
        clauses.push(format!(
            "EXISTS (SELECT 1 FROM item_tags it JOIN tags t ON t.id = it.tag_id
             WHERE it.item_id = i.id AND t.name COLLATE NOCASE IN ({}))",
            marks.join(", ")
        ));
    }
    for kind in &query.hidden_kinds {
        clauses.push(
            match kind.as_str() {
                "image" => "NOT (i.kind = 'image' AND i.file_name NOT LIKE '%.gif')",
                "gif" => "NOT (i.kind = 'image' AND i.file_name LIKE '%.gif')",
                "video" => "i.kind <> 'video'",
                "audio" => "i.kind <> 'audio'",
                "file" => "i.kind <> 'file'",
                _ => return Err(Error::InvalidRequest),
            }
            .to_owned(),
        );
    }
    let mut join = String::new();
    let order = match query.sort {
        // The user's own order belongs to the view being looked at, so the
        // same item can sit differently in a folder and in its parent.
        // Every listed item has a stored position, so the index serves the order.
        SortKey::Manual => {
            lib.settle(conn, &query.folder_id, filtering || query.deep)?;
            params.push(Value::Text(query.folder_id.clone()));
            let n = params.len();
            join = format!("JOIN view_order vo ON vo.view_id = ?{n} AND vo.item_id = i.id");
            "vo.position, i.id".to_owned()
        }
        // The seed is a number of ours, never text, so it goes into the statement as it is.
        SortKey::Shuffle => format!("shuffle_key(i.id, {}), i.id", query.seed as i64),
        sort => order_by(sort).to_owned(),
    };
    Ok((with, join, clauses.join(" AND "), order, params))
}

fn order_by(sort: SortKey) -> &'static str {
    match sort {
        SortKey::Newest => "i.modified DESC, i.id",
        SortKey::Oldest => "i.modified ASC, i.id",
        SortKey::Name => "i.title COLLATE NOCASE, i.id",
        SortKey::Size => "i.size DESC, i.id",
        SortKey::Manual | SortKey::Shuffle => unreachable!("this order depends on the query; see filter"),
    }
}

/// Where an item lands in a shuffle: a well mixed number from its id and the seed. Ordering by it is a uniform random
/// permutation for each seed (equal keys are 2^-63 events, and the id breaks them), and it needs no list in memory,
/// so every page of a huge folder agrees with the others.
pub(crate) fn shuffle_key(id: &str, seed: u64) -> i64 {
    // FNV-1a over the id, then two rounds of the splitmix64 finalizer with the seed folded in.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in id.bytes() {
        h = (h ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    let mut z = h ^ seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    for _ in 0..2 {
        z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
    }
    (z >> 1) as i64
}

fn item_from_row(row: &Row<'_>) -> rusqlite::Result<Item> {
    let kind: String = row.get(3)?;
    let tags: Option<String> = row.get(9)?;
    // The query already lists them in the order they were given.
    let tags: Vec<String> = tags.map(|t| t.split(TAG_SEP).map(str::to_owned).collect()).unwrap_or_default();
    Ok(Item {
        id: row.get(0)?,
        folder_id: row.get(10)?,
        // The caller says which zone the row came from.
        zone: ZoneKind::Public,
        sealed: false,
        title: row.get(1)?,
        name: row.get(2)?,
        kind: ItemKind::parse(&kind).unwrap_or(ItemKind::Image),
        size: row.get::<_, i64>(4)?.max(0) as u64,
        modified: row.get(5)?,
        tags,
        width: row.get(6)?,
        height: row.get(7)?,
        duration: row.get::<_, Option<i64>>(11)?.map(|d| d.max(0) as u64),
        missing: row.get::<_, i64>(8)? != 0,
        vault: false,
        locked: false,
        name_hidden: false,
        tags_hidden: false,
    })
}

impl Library {
    /// One page of matching items, plus how many match in total.
    pub fn list_items(&self, query: &ItemQuery, offset: u64, limit: u64) -> Result<ItemPage> {
        let zone = self.zone_of_folder(&query.folder_id);
        let mut page = Self::not_there(self.with_index(zone, |conn| Self::list_items_in(conn, self, query, offset, limit.min(1000))))?;
        let shown = self.shown_zone(zone);
        page.items.iter_mut().for_each(|item| (item.zone, item.sealed) = (shown, zone != ZoneKind::Public));
        Ok(page)
    }

    pub(crate) fn list_items_in(conn: &Connection, lib: &Library, query: &ItemQuery, offset: u64, limit: u64) -> Result<ItemPage> {
        let (with, join, clause, order, mut params) = filter(lib, conn, query)?;
        // The manual order's view id is the last parameter and only the ORDER BY uses it.
        let counted = params.len() - usize::from(matches!(query.sort, SortKey::Manual));
        let total: i64 =
            conn.query_row(&format!("{with} SELECT COUNT(*) FROM items i WHERE {clause}"), params_from_iter(params[..counted].iter()), |r| r.get(0))?;
        params.push(Value::Integer(limit.min(i64::MAX as u64) as i64));
        params.push(Value::Integer(offset.min(i64::MAX as u64) as i64));
        let (l, o) = (params.len() - 1, params.len());
        let sql = format!("{with} SELECT {ITEM_COLUMNS} FROM items i {join} WHERE {clause} ORDER BY {} LIMIT ?{l} OFFSET ?{o}", order);
        let mut stmt = conn.prepare(&sql)?;
        let items = stmt.query_map(params_from_iter(params.iter()), item_from_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(ItemPage { items, total: total.max(0) as u64 })
    }

    /// Ids of every matching item, in order (for select all).
    pub fn list_item_ids(&self, query: &ItemQuery) -> Result<Vec<String>> {
        self.list_column(query, "i.id", |r| r.get(0))
    }

    /// Height / width of every matching item, in order (masonry layout).
    pub fn list_shapes(&self, query: &ItemQuery) -> Result<Vec<f32>> {
        self.list_column(query, "i.width, i.height", |r| {
            let (w, h): (i64, i64) = (r.get(0)?, r.get(1)?);
            Ok(if w > 0 { h as f32 / w as f32 } else { 1.0 })
        })
    }

    fn list_column<T>(&self, query: &ItemQuery, columns: &str, map: impl FnMut(&Row<'_>) -> rusqlite::Result<T>) -> Result<Vec<T>> {
        let zone = self.zone_of_folder(&query.folder_id);
        Self::not_there(self.with_index(zone, |conn| {
            let (with, join, clause, order, params) = filter(self, conn, query)?;
            let sql = format!("{with} SELECT {columns} FROM items i {join} WHERE {clause} ORDER BY {order}");
            let mut stmt = conn.prepare(&sql)?;
            let out = stmt.query_map(params_from_iter(params.iter()), map)?.collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(out)
        }))
    }

    /// Tags used in a folder and its subfolders, most used first.
    pub fn list_tags(&self, folder_id: &str) -> Result<Vec<TagCount>> {
        let start = if folder_id == ROOT { PUBLIC_ROOT } else { folder_id };
        Self::not_there(self.with_index(self.zone_of_folder(start), |conn| Self::list_tags_in(conn, start)))
    }

    fn list_tags_in(conn: &Connection, start: &str) -> Result<Vec<TagCount>> {
        Self::require_folder(conn, start)?;
        let mut stmt = conn.prepare(&format!(
            "{SUBTREE} SELECT t.name, COUNT(*) AS n FROM items i
             JOIN item_tags it ON it.item_id = i.id JOIN tags t ON t.id = it.tag_id
             WHERE i.folder_id IN (SELECT id FROM sub)
             GROUP BY t.id ORDER BY n DESC, t.name"
        ))?;
        let tags = stmt.query_map([start], |r| Ok(TagCount { tag: r.get(0)?, count: r.get::<_, i64>(1)? as u64 }))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(tags)
    }

    /// Path and content type of an item's original file.
    pub fn item_file(&self, id: &str) -> Result<(std::path::PathBuf, &'static str)> {
        let path = {
            let conn = self.db();
            self.item_path(&conn, id)?
        };
        let mut head = [0u8; 16];
        let n = std::io::Read::read(&mut std::fs::File::open(&path)?, &mut head)?;
        let mime = sniff_viewable(&path, &head[..n]).ok_or(Error::Unsupported)?;
        Ok((path, mime))
    }
}

/// Content type of a picture, a song or a video the viewer can open.
pub(crate) fn sniff_viewable(path: &std::path::Path, head: &[u8]) -> Option<&'static str> {
    sniff_mime(head).or_else(|| media::sniff_audio(path, head)).or_else(|| media::sniff_video(head))
}

/// Content type from the first bytes; only formats the viewer shows.
pub(crate) fn sniff_mime(head: &[u8]) -> Option<&'static str> {
    Some(match head {
        [0xff, 0xd8, 0xff, ..] => "image/jpeg",
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [b'G', b'I', b'F', b'8', ..] => "image/gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        [b'B', b'M', ..] => "image/bmp",
        [0x00, 0x00, 0x01, 0x00, ..] => "image/x-icon",
        [b'I', b'I', 0x2a, 0x00, ..] | [b'M', b'M', 0x00, 0x2a, ..] => "image/tiff",
        _ => return None,
    })
}
