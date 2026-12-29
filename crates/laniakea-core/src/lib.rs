//! Laniakea core: the library on disk, with no HTTP and no UI (GDD 6.2).
//!
//! Only the Public zone exists so far. Its files are real files under
//! `Public/`, indexed in SQLite. Encrypted zones come in 0.2.

mod audio;
mod backup;
mod db;
mod decoder;
mod eq;
mod error;
mod export;
mod filevault;
mod folders;
mod headers;
mod ids;
mod import;
mod importtree;
mod layout;
mod leftovers;
mod library;
#[cfg(test)]
mod load_tests;
mod marks;
mod media;
mod migration;
mod model;
mod movetree;
mod names;
mod played;
mod query;
mod reorder;
mod resume;
mod rootview;
mod scan;
mod sealed;
mod sealer;
mod tags;
mod tagsync;
mod thumbs;
mod titles;
mod transfer;
mod trash;
mod trashbin;
mod unindexed;
mod vault;
mod views;
mod watch;
mod wipe;
mod zoneimport;
mod zoneindex;
mod zonemove;
mod zones;
mod zonetags;
mod zonetrash;

pub use backup::{
    Backup, BackupInfo, BackupParts, MergePlan, Merged, Settings, ZoneParts, can_restore_into, check_backup, discard_incoming, incoming_dir, read_backup_info,
    replace_library, restore_backup,
};
pub use decoder::Decoder;
#[cfg(feature = "test-decoder")]
pub use decoder::InProcessDecoder;
pub use error::{Error, Result};
pub use headers::{load_header, store_header};
pub use ids::{HIDDEN_ROOT, PRIVATE_ROOT, PUBLIC_ROOT};
pub use importtree::ImportPlan;
pub use laniakea_crypto::container::SealedPart;
pub use laniakea_worker::AudioInfo;
pub use layout::{FORMAT, Layout};
pub use library::{Library, ROOT};
pub use model::*;
pub use movetree::MovePlan;
pub use scan::ScanReport;
pub use sealed::SealedReader;
pub use sealer::{NoSealer, SealStream, Sealer, Sealing};
pub use tags::{check_tag_name, normalize_tag};
pub use tagsync::PendingRename;
pub use transfer::{CutTransfer, Stopped};
pub use trash::TRASH_DAYS;
pub use trashbin::TrashEntry;
pub use vault::Protected;
pub use views::{FolderView, ViewChange, ViewField};
pub use watch::{Check, Watch};
pub use zonemove::{MoveReport, MovedFolder, MovedItem};
pub use zones::{ZoneEntry, ZoneRegistry};
