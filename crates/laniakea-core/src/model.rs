//! Shapes shared with the service API. Field names follow the UI contract
//! (`ui/src/lib/api/types.ts`), so they serialize in camelCase.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The id of a folder with a password of its own, which is also the name of the directory that holds what is in it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VaultId([u8; 16]);

impl VaultId {
    pub(crate) fn new() -> Self {
        Self::parse(&crate::ids::new_id()).expect("a new id is valid")
    }

    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.len() == 32 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        let byte = |n: usize| u8::from_str_radix(&text[2 * n..2 * n + 2], 16).expect("two digits");
        digits.then(|| Self(std::array::from_fn(byte)))
    }
}

impl fmt::Display for VaultId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&crate::ids::hex(&self.0))
    }
}

impl fmt::Debug for VaultId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}")
    }
}

/// A part of the library with an index of its own. All but Public are encrypted and opened with a password.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ZoneKind {
    Public,
    Private,
    Hidden,
    /// What is in a folder with a password of its own, wherever that folder is (`vault.rs`).
    Vault(VaultId),
}

impl ZoneKind {
    /// Public shows its content to anyone, Private that it exists, Hidden neither. What has a password of its own is
    /// seen by fewer people than anything around it.
    pub fn is_more_visible_than(self, other: ZoneKind) -> bool {
        let rank = |zone| match zone {
            ZoneKind::Public => 0,
            ZoneKind::Private => 1,
            ZoneKind::Hidden => 2,
            ZoneKind::Vault(_) => 3,
        };
        rank(self) < rank(other)
    }

    /// One for each kind, for tests to make keys from.
    #[cfg(test)]
    pub(crate) fn number(self) -> u8 {
        match self {
            ZoneKind::Public => 0,
            ZoneKind::Private => 1,
            ZoneKind::Hidden => 2,
            ZoneKind::Vault(id) => 100 + id.to_string().bytes().fold(0, |sum: u8, byte| sum.wrapping_add(byte)) % 100,
        }
    }

    /// How a zone is written down.
    pub(crate) fn name(self) -> String {
        match self {
            ZoneKind::Public => "public".to_owned(),
            ZoneKind::Private => "private".to_owned(),
            ZoneKind::Hidden => "hidden".to_owned(),
            ZoneKind::Vault(id) => format!("vault:{id}"),
        }
    }

    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name {
            "public" => Some(ZoneKind::Public),
            "private" => Some(ZoneKind::Private),
            "hidden" => Some(ZoneKind::Hidden),
            _ => name.strip_prefix("vault:").and_then(VaultId::parse).map(ZoneKind::Vault),
        }
    }
}

impl Serialize for ZoneKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.name())
    }
}

impl<'de> Deserialize<'de> for ZoneKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        ZoneKind::parse(&name).ok_or_else(|| serde::de::Error::custom("unknown zone"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    Image,
    Video,
    Audio,
    Link,
    Note,
    Pdf,
    /// Anything else: kept as it is, listed by name, and never opened by the app.
    File,
}

impl ItemKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ItemKind::Image => "image",
            ItemKind::Video => "video",
            ItemKind::Audio => "audio",
            ItemKind::Link => "link",
            ItemKind::Note => "note",
            ItemKind::Pdf => "pdf",
            ItemKind::File => "file",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "image" => ItemKind::Image,
            "video" => ItemKind::Video,
            "audio" => ItemKind::Audio,
            "link" => ItemKind::Link,
            "note" => ItemKind::Note,
            "pdf" => ItemKind::Pdf,
            "file" => ItemKind::File,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderNode {
    pub id: String,
    /// Empty for zone roots: the UI labels them from its translations.
    pub name: String,
    /// The zone it is seen in: Public, Private or Hidden.
    pub zone: ZoneKind,
    pub zone_root: bool,
    /// What it holds is encrypted: it is in a protected zone, or in a folder with a password of its own.
    pub sealed: bool,
    /// It has a password of its own.
    pub vault: bool,
    /// Its name is only told while it is unlocked; until then `name` is empty.
    pub name_hidden: bool,
    /// Direct items. Absent while the folder is locked (never leak counts).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u64>,
    pub locked: bool,
    /// One of the files it lists has a password of its own and is open, so not all it lists is as readable as the rest.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub open_files: bool,
    pub children: Vec<FolderNode>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    /// The folder that holds it, so the app can show where it is.
    pub folder_id: String,
    /// The root lists items of several zones together. As in [`FolderNode`], one of the three the user knows.
    pub zone: ZoneKind,
    /// It is encrypted.
    pub sealed: bool,
    pub title: String,
    pub name: String,
    pub kind: ItemKind,
    pub size: u64,
    /// Unix time in milliseconds.
    pub modified: i64,
    pub tags: Vec<String>,
    pub width: u32,
    pub height: u32,
    /// Length of a video in milliseconds, once known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<u64>,
    /// The file is gone from disk (shown in red, GDD 5.5).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub missing: bool,
    /// It has a password of its own (`filevault.rs`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub vault: bool,
    /// It is locked, so nothing is told but its id and what is not hidden: its kind, size and dates are not the real ones.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// Its name is only told while it is unlocked.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub name_hidden: bool,
    /// The same, for its tags.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tags_hidden: bool,
}

/// A moment the user marked in a video.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mark {
    pub id: i64,
    /// Where in the video, in milliseconds.
    pub at_ms: u64,
    /// What the user called it; empty until they do.
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TagFilter {
    pub tag: String,
    pub exclude: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortKey {
    #[default]
    Newest,
    Oldest,
    Name,
    Size,
    /// The order the user gave the items inside the folder.
    Manual,
    /// A random order that holds still: the same `seed` gives the same order, so pages and a refresh agree.
    Shuffle,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemQuery {
    pub folder_id: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub tags: Vec<TagFilter>,
    /// Items that have at least one of these (an "or" group, next to the "and" of `tags`).
    #[serde(default)]
    pub any_tags: Vec<String>,
    /// Kinds of file to leave out: `image`, `gif`, `video` or `audio`. A GIF is an image to the library but
    /// has its own entry here, and `image` leaves GIFs alone. Unknown names are refused.
    #[serde(default)]
    pub hidden_kinds: Vec<String>,
    #[serde(default)]
    pub sort: SortKey,
    /// Which shuffle `SortKey::Shuffle` means; another number is another order.
    #[serde(default)]
    pub seed: u64,
    /// Also list the items of every folder under `folder_id`, like a flat
    /// file explorer. Filters already do, and the root always does.
    #[serde(default)]
    pub deep: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemPage {
    pub items: Vec<Item>,
    pub total: u64,
}

/// A tag as the user manages it.
#[derive(Debug, Clone, Serialize)]
pub struct TagInfo {
    pub name: String,
    pub color: Option<String>,
    pub count: u64,
    /// The unlocked zones whose index holds this tag. Filled by the calls that merge zones; empty on a single index.
    pub zones: Vec<ZoneKind>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TagCount {
    pub tag: String,
    pub count: u64,
}

/// What to do with the originals when importing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportMode {
    /// Leave the originals where they are.
    Copy,
    /// Remove each original once its copy is verified (INV-D4).
    Move,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ImportReport {
    pub imported: u64,
    /// Left where it was: a name the library cannot use, or a kind of file the zone cannot hold yet.
    pub skipped: u64,
    /// Could not be read or written.
    pub failed: u64,
}
