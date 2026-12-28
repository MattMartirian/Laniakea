//! Shapes shared with the service API. Field names follow the UI contract
//! (`ui/src/lib/api/types.ts`), so they serialize in camelCase.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ZoneKind {
    Public,
    Private,
    Hidden,
}

impl ZoneKind {
    /// Public shows its content to anyone, Private that it exists, Hidden neither.
    pub fn is_more_visible_than(self, other: ZoneKind) -> bool {
        (self as u8) < other as u8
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
    pub zone: ZoneKind,
    pub zone_root: bool,
    /// Direct items. Absent while the folder is locked (never leak counts).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u64>,
    pub locked: bool,
    pub children: Vec<FolderNode>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    /// The folder that holds it, so the app can show where it is.
    pub folder_id: String,
    /// The root lists items of several zones together.
    pub zone: ZoneKind,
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
