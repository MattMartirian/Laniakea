//! Library errors. Messages carry codes and opaque ids only, never file names,
//! paths or tags (INV-S15): they may end up in logs or HTTP responses.

/// Everything that can go wrong in the library.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The folder or item does not exist (or is not visible to the caller).
    #[error("not_found")]
    NotFound,
    /// A folder or file name the library refuses (empty, reserved, too long...).
    #[error("invalid_name")]
    InvalidName,
    /// A folder with the same name already exists next to it.
    #[error("name_taken")]
    NameTaken,
    /// The file is not of a kind this can be done with.
    #[error("unsupported")]
    Unsupported,
    /// The request does not make sense (moving a zone root, for example).
    #[error("invalid_request")]
    InvalidRequest,
    /// The library folder was written by a newer version of Laniakea (INV-D3).
    #[error("format_too_new")]
    FormatTooNew,
    /// A copied file did not match its original, so the original was kept.
    #[error("verify_failed")]
    VerifyFailed,
    #[error("io: {0}")]
    Io(std::io::ErrorKind),
    #[error("database")]
    Database,
    #[error("image")]
    Image,
    /// The media worker cannot be started.
    #[error("worker_unavailable")]
    WorkerUnavailable,
    /// The zone is locked, or the key does not open its index.
    #[error("locked")]
    Locked,
    /// Neither the key header nor its copy could be read as a valid header.
    #[error("header_damaged")]
    HeaderDamaged,
    /// The file made the media worker fail or hang, so it is not tried again.
    #[error("not_processable")]
    NotProcessable,
    /// The library's drive has no room for what was asked.
    #[error("no_space")]
    NoSpace,
    /// The folder's own trash has something in it, which would be lost with its password.
    #[error("trash_not_empty")]
    TrashNotEmpty,
    /// The user stopped the work.
    #[error("cancelled")]
    Cancelled,
}

impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Self {
        // One of ours that went through a reader.
        let err = match err.downcast::<Error>() {
            Ok(ours) => return ours,
            Err(err) => err,
        };
        match err.kind() {
            std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded => Error::NoSpace,
            // Only the kind: the full error may include a path.
            kind => Error::Io(kind),
        }
    }
}

impl From<rusqlite::Error> for Error {
    fn from(err: rusqlite::Error) -> Self {
        match err {
            rusqlite::Error::QueryReturnedNoRows => Error::NotFound,
            rusqlite::Error::SqliteFailure(failure, _) if failure.code == rusqlite::ErrorCode::DiskFull => Error::NoSpace,
            // Constraint messages can quote values, so they are dropped.
            _ => Error::Database,
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
