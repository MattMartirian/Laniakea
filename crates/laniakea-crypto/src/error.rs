//! Error type. Messages never contain key material, names or paths (INV-S15).

use core::fmt;

pub type Result<T> = core::result::Result<T, Error>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Authentication failed: wrong key or password, or the data was
    /// modified, truncated, reordered or swapped. Deliberately one variant:
    /// callers and users get no hint about which one happened.
    Authentication,
    /// The data is not in a format this version understands (bad magic,
    /// unknown algorithm, malformed header).
    Format(&'static str),
    /// The data was written by a newer format version (INV-D3).
    UnsupportedVersion(u16),
    /// Argon2id parameters outside the accepted range.
    KdfParams(&'static str),
    /// Not enough memory for the requested Argon2id parameters.
    OutOfMemory,
    /// The file is larger than the container format allows.
    TooLarge,
    /// Underlying I/O error (kind only, never a path).
    Io(std::io::ErrorKind),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Authentication => f.write_str("authentication failed"),
            Error::Format(what) => write!(f, "invalid format: {what}"),
            Error::UnsupportedVersion(v) => write!(f, "unsupported format version {v}"),
            Error::KdfParams(what) => write!(f, "invalid key derivation parameters: {what}"),
            Error::OutOfMemory => f.write_str("not enough memory for key derivation"),
            Error::TooLarge => f.write_str("file too large for this container format"),
            Error::Io(kind) => write!(f, "i/o error: {kind}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.kind())
    }
}

impl From<aead::Error> for Error {
    fn from(_: aead::Error) -> Self {
        Error::Authentication
    }
}

impl From<Error> for std::io::Error {
    fn from(e: Error) -> Self {
        match e {
            Error::Io(kind) => kind.into(),
            Error::Authentication => std::io::Error::new(std::io::ErrorKind::InvalidData, e),
            other => std::io::Error::new(std::io::ErrorKind::InvalidData, other),
        }
    }
}
