//! Laniakea core: the library on disk, with no HTTP and no UI (GDD 6.2).
//!
//! Only the Public zone exists so far. Its files are real files under
//! `Public/`, indexed in SQLite. Encrypted zones come in 0.2.

mod audio;
mod db;
mod decoder;
mod error;
mod folders;
mod headers;
mod ids;
mod import;
mod layout;
mod library;
#[cfg(test)]
mod load_tests;
mod marks;
mod eq;
mod resume;
mod media;
mod model;
mod names;
mod query;
mod reorder;
mod scan;
mod tags;
mod tagsync;
mod thumbs;
mod titles;
mod trash;
mod trashbin;
mod views;
mod zoneimport;
mod zonemove;
mod zonetags;
mod zonetrash;
mod zoneindex;
mod rootview;
mod sealer;
mod zones;

pub use decoder::Decoder;
pub use laniakea_worker::AudioInfo;
#[cfg(feature = "test-decoder")]
pub use decoder::InProcessDecoder;
pub use sealer::{SealStream, Sealer};
pub use error::{Error, Result};
pub use ids::{HIDDEN_ROOT, PRIVATE_ROOT, PUBLIC_ROOT};
pub use layout::{FORMAT, Layout};
pub use library::{Library, ROOT};
pub use model::*;
pub use scan::ScanReport;
pub use tags::{check_tag_name, normalize_tag};
pub use trash::TRASH_DAYS;
pub use tagsync::PendingRename;
pub use trashbin::TrashEntry;
pub use zonemove::MovedItem;
pub use views::{FolderView, ViewChange, ViewField};
pub use headers::{load_header, store_header};
pub use zones::{ZoneEntry, ZoneRegistry};
