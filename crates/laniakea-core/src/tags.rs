//! Tags the user manages (docs/tags.md): create, assign, remove, rename, merge,
//! colour and delete, and which of them are left without files.

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::{Error, Result};
use crate::ids;
use crate::library::Library;
use crate::model::TagInfo;

const MAX_NAME_CHARS: usize = 64;

/// A tag name as stored: lowercase, with every run of spaces turned into one `_`, one to 64
/// characters, nothing that is not text.
pub fn check_tag_name(name: &str) -> Result<String> {
    let name = normalize_tag(name);
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS || name.chars().any(char::is_control) {
        return Err(Error::InvalidName);
    }
    Ok(name)
}

/// The form a tag name is kept in, also used to read what someone types in a filter.
pub fn normalize_tag(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join("_").to_lowercase()
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis().min(i64::MAX as u128) as i64)
}

/// The id of the tag with this name (ignoring case), made when it does not exist yet.
/// A tag made on purpose has no files yet and must not be asked about as an orphan.
pub(crate) fn tag_id(conn: &Connection, name: &str, created_empty: bool) -> Result<i64> {
    if let Some(id) = conn.query_row("SELECT id FROM tags WHERE name = ?1 COLLATE NOCASE", [name], |r| r.get(0)).optional()? {
        return Ok(id);
    }
    conn.execute(
        "INSERT INTO tags (name, color, updated, kept) VALUES (?1, ?2, ?3, ?4)",
        params![name, pastel(name), now(), created_empty as i64],
    )?;
    Ok(conn.last_insert_rowid())
}

/// A pastel colour for a new tag: a hue picked at random, with fixed saturation and lightness so the
/// text on the tinted pill stays readable. Randomness is not secret here, only variety.
fn pastel(name: &str) -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write(name.as_bytes());
    let hue = (hasher.finish() % 360) as f64;
    let (s, l) = (0.65_f64, 0.78_f64);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (hue / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let byte = |v: f64| ((v + m) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", byte(r), byte(g), byte(b))
}

fn info(conn: &Connection, name: &str) -> Result<TagInfo> {
    Ok(conn.query_row(
        "SELECT t.name, t.color, (SELECT COUNT(*) FROM item_tags it WHERE it.tag_id = t.id)
         FROM tags t WHERE t.name = ?1 COLLATE NOCASE",
        [name],
        |r| Ok(TagInfo { name: r.get(0)?, color: r.get(1)?, count: r.get::<_, i64>(2)?.max(0) as u64 }),
    )?)
}

impl Library {
    /// Every tag, most used first, with how many files carry it.
    pub fn list_all_tags(&self) -> Result<Vec<TagInfo>> {
        Self::all_tags_in(&self.db())
    }

    pub(crate) fn all_tags_in(conn: &Connection) -> Result<Vec<TagInfo>> {
        let mut stmt = conn.prepare(
            "SELECT t.name, t.color, COUNT(it.item_id) AS n FROM tags t
             LEFT JOIN item_tags it ON it.tag_id = t.id GROUP BY t.id ORDER BY n DESC, t.name COLLATE NOCASE",
        )?;
        let tags = stmt
            .query_map([], |r| Ok(TagInfo { name: r.get(0)?, color: r.get(1)?, count: r.get::<_, i64>(2)?.max(0) as u64 }))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(tags)
    }

    /// Makes a tag (or returns the one that already has that name) on purpose, with no files yet.
    pub fn create_tag(&self, name: &str) -> Result<TagInfo> {
        Self::create_tag_in(&self.db(), &check_tag_name(name)?)
    }

    pub(crate) fn create_tag_in(conn: &Connection, name: &str) -> Result<TagInfo> {
        tag_id(conn, name, true)?;
        info(conn, name)
    }

    /// Gives every one of `tags` to every one of `item_ids`, making the tags that do not exist yet.
    /// Items that are not there are skipped. Returns how many items now carry them.
    pub fn tag_items(&self, item_ids: &[String], tags: &[String]) -> Result<u64> {
        let names: Vec<String> = tags.iter().map(|t| check_tag_name(t)).collect::<Result<_>>()?;
        Self::tag_items_in(&self.db(), item_ids, &names)
    }

    /// [`Library::tag_items`] on one index (Public's, or an open zone's).
    pub(crate) fn tag_items_in(conn: &Connection, item_ids: &[String], names: &[String]) -> Result<u64> {
        let tx = conn.unchecked_transaction()?;
        let mut touched = 0;
        {
            let mut exists = tx.prepare("SELECT 1 FROM items WHERE id = ?1")?;
            let mut add = tx.prepare("INSERT OR IGNORE INTO item_tags (item_id, tag_id, added) VALUES (?1, ?2, ?3)")?;
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros() as i64);
            let ids: Vec<i64> = names.iter().map(|n| tag_id(&tx, n, false)).collect::<Result<_>>()?;
            for item in item_ids.iter().filter(|id| ids::is_valid_id(id)) {
                if !exists.exists([item])? {
                    continue;
                }
                for tag in &ids {
                    add.execute(params![item, tag, now])?;
                }
                touched += 1;
            }
        }
        // A tag with files again is no longer "kept empty": asking about it makes sense later.
        tx.execute("UPDATE tags SET kept = 0 WHERE id IN (SELECT tag_id FROM item_tags)", [])?;
        tx.commit()?;
        Ok(touched)
    }

    /// Takes `tag` off every one of `item_ids`. Returns the tags that have no files left because of it.
    pub fn untag_items(&self, item_ids: &[String], tag: &str) -> Result<Vec<String>> {
        Self::untag_items_in(&self.db(), item_ids, &check_tag_name(tag)?)?;
        self.orphan_tags()
    }

    /// [`Library::untag_items`] on one index, without the orphan question.
    pub(crate) fn untag_items_in(conn: &Connection, item_ids: &[String], name: &str) -> Result<()> {
        let Some(id) = conn.query_row("SELECT id FROM tags WHERE name = ?1 COLLATE NOCASE", [name], |r| r.get::<_, i64>(0)).optional()? else {
            return Ok(());
        };
        for item in item_ids.iter().filter(|i| ids::is_valid_id(i)) {
            conn.execute("DELETE FROM item_tags WHERE item_id = ?1 AND tag_id = ?2", params![item, id])?;
        }
        Ok(())
    }

    /// Tags with no files that the user did not make empty on purpose or choose to keep.
    pub fn orphan_tags(&self) -> Result<Vec<String>> {
        Self::orphan_tags_in(&self.db())
    }

    pub(crate) fn orphan_tags_in(conn: &Connection) -> Result<Vec<String>> {
        let mut stmt = conn.prepare(
            "SELECT name FROM tags WHERE kept = 0 AND NOT EXISTS (SELECT 1 FROM item_tags WHERE tag_id = tags.id)
             ORDER BY name COLLATE NOCASE",
        )?;
        Ok(stmt.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }

    /// The user chose to keep an orphan: it is not asked about again.
    pub fn keep_tag(&self, name: &str) -> Result<()> {
        Self::keep_tag_in(&self.db(), &check_tag_name(name)?)
    }

    pub(crate) fn keep_tag_in(conn: &Connection, name: &str) -> Result<()> {
        conn.execute("UPDATE tags SET kept = 1 WHERE name = ?1 COLLATE NOCASE", [name])?;
        Ok(())
    }

    /// Removes a tag from every file and from the list.
    pub fn delete_tag(&self, name: &str) -> Result<()> {
        Self::delete_tag_in(&self.db(), &check_tag_name(name)?)
    }

    pub(crate) fn delete_tag_in(conn: &Connection, name: &str) -> Result<()> {
        let id: i64 = conn.query_row("SELECT id FROM tags WHERE name = ?1 COLLATE NOCASE", [name], |r| r.get(0))?;
        conn.execute("DELETE FROM item_tags WHERE tag_id = ?1", [id])?;
        conn.execute("DELETE FROM tags WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Renames a tag. If another tag already has the new name, the two become one: its files
    /// keep both, and it keeps the colour of the more recently changed. Returns the tag now.
    pub fn rename_tag(&self, old: &str, new: &str) -> Result<TagInfo> {
        Self::rename_tag_in(&self.db(), &check_tag_name(old)?, &check_tag_name(new)?)
    }

    pub(crate) fn rename_tag_in(conn: &Connection, old: &str, new: &str) -> Result<TagInfo> {
        let (old, new) = (old.to_owned(), new.to_owned());
        let from: i64 = conn.query_row("SELECT id FROM tags WHERE name = ?1 COLLATE NOCASE", [&old], |r| r.get(0))?;
        let into: Option<i64> = conn.query_row("SELECT id FROM tags WHERE name = ?1 COLLATE NOCASE", [&new], |r| r.get(0)).optional()?;
        let tx = conn.unchecked_transaction()?;
        match into {
            Some(into) if into != from => {
                tx.execute("INSERT OR IGNORE INTO item_tags (item_id, tag_id) SELECT item_id, ?2 FROM item_tags WHERE tag_id = ?1", params![from, into])?;
                tx.execute(
                    "UPDATE tags SET color = (SELECT color FROM tags WHERE id = ?1), updated = ?3
                     WHERE id = ?2 AND (SELECT updated FROM tags WHERE id = ?1) > updated",
                    params![from, into, now()],
                )?;
                tx.execute("DELETE FROM item_tags WHERE tag_id = ?1", [from])?;
                tx.execute("DELETE FROM tags WHERE id = ?1", [from])?;
            }
            // The same tag with other capitals, or a name nobody has.
            _ => {
                tx.execute("UPDATE tags SET name = ?1, updated = ?2 WHERE id = ?3", params![new, now(), from])?;
            }
        }
        tx.commit()?;
        info(conn, &new)
    }

    /// Sets (or clears, with `None`) a tag's colour, as `#rrggbb`.
    pub fn set_tag_color(&self, name: &str, color: Option<&str>) -> Result<()> {
        Self::set_tag_color_in(&self.db(), &check_tag_name(name)?, color)
    }

    pub(crate) fn set_tag_color_in(conn: &Connection, name: &str, color: Option<&str>) -> Result<()> {
        if let Some(c) = color
            && !(c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err(Error::InvalidRequest);
        }
        let n = conn.execute(
            "UPDATE tags SET color = ?1, updated = ?2 WHERE name = ?3 COLLATE NOCASE",
            params![color, now(), name],
        )?;
        if n == 0 { Err(Error::NotFound) } else { Ok(()) }
    }

    /// Existing tags whose name looks like a mistyped `name` (docs/tags.md): one edit for names of
    /// five letters or more, two for nine or more. A hint for the user, never applied alone.
    pub fn similar_tags(&self, name: &str) -> Result<Vec<String>> {
        let name = check_tag_name(name)?;
        let conn = self.db();
        let mut stmt = conn.prepare("SELECT name FROM tags")?;
        let all: Vec<String> = stmt.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(Self::similar_among(&name, all))
    }

    /// The names in `all` that look like a mistyped `name` (see [`Library::similar_tags`]).
    pub(crate) fn similar_among(name: &str, all: Vec<String>) -> Vec<String> {
        let wanted = fold(name);
        let reach = match wanted.chars().count() {
            0..=4 => return Vec::new(),
            5..=8 => 1,
            _ => 2,
        };
        all.into_iter().filter(|t| fold(t) != wanted && edit_distance(&fold(t), &wanted) <= reach).collect()
    }
}

/// Lowercase with the common accents removed, so "Café" and "cafe" compare equal.
fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// Optimal string alignment distance: insertions, deletions, substitutions and swaps of neighbours.
fn edit_distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut rows = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in rows.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in rows[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (rows[i - 1][j] + 1).min(rows[i][j - 1] + 1).min(rows[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(rows[i - 2][j - 2] + 1);
            }
            rows[i][j] = best;
        }
    }
    rows[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_count_the_edits_people_make_when_they_type() {
        assert_eq!(edit_distance("recetas", "rezetas"), 1);
        assert_eq!(edit_distance("recetas", "recteas"), 1);
        assert_eq!(edit_distance("contrato", "contratos"), 1);
        assert_eq!(edit_distance("afecto", "efecto"), 1);
        assert_eq!(edit_distance("viajes", "fotos"), 5);
        assert_eq!(fold("Café"), "cafe");
    }
}
