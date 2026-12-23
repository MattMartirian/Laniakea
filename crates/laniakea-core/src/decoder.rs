//! Who decodes untrusted files. In the app it is the media worker, a separate
//! process without keys (docs/process-isolation.md); there is no decoding
//! inside this process. Tests may use `InProcessDecoder` (feature `test-decoder`).

use laniakea_worker::{AudioInfo, ExifEntry, Failure};
use laniakea_worker::client::{ClientError, WorkerPool};

use crate::error::{Error, Result};

pub trait Decoder: Send + Sync {
    /// Width and height as the image is meant to be seen (orientation applied).
    fn probe(&self, bytes: Vec<u8>) -> Result<(u32, u32)>;
    /// A thumbnail that fits `max_edge`: its content type and bytes.
    fn thumbnail(&self, bytes: Vec<u8>, max_edge: u32) -> Result<(String, Vec<u8>)>;
    /// The camera data and place of a photo, as rows of text; empty when there is none.
    fn exif(&self, bytes: Vec<u8>) -> Result<Vec<ExifEntry>>;
    /// What a song says about itself and how it looks.
    fn audio_info(&self, bytes: Vec<u8>) -> Result<AudioInfo>;
    /// The picture embedded in a song as a thumbnail; `Unsupported` when it has none.
    fn audio_cover(&self, bytes: Vec<u8>, max_edge: u32) -> Result<(String, Vec<u8>)>;
}

fn failure(failure: Failure) -> Error {
    match failure {
        Failure::Unsupported => Error::Unsupported,
        Failure::TooBig | Failure::Corrupt | Failure::Internal => Error::Image,
    }
}

impl From<ClientError> for Error {
    fn from(err: ClientError) -> Self {
        match err {
            ClientError::Unavailable => Error::WorkerUnavailable,
            ClientError::Timeout | ClientError::Crashed | ClientError::NotProcessable => Error::NotProcessable,
            ClientError::Failed(f) => failure(f),
        }
    }
}

impl Decoder for WorkerPool {
    fn probe(&self, bytes: Vec<u8>) -> Result<(u32, u32)> {
        Ok(WorkerPool::probe(self, bytes)?)
    }

    fn thumbnail(&self, bytes: Vec<u8>, max_edge: u32) -> Result<(String, Vec<u8>)> {
        Ok(WorkerPool::thumbnail(self, bytes, max_edge)?)
    }

    fn exif(&self, bytes: Vec<u8>) -> Result<Vec<ExifEntry>> {
        Ok(WorkerPool::exif(self, bytes)?)
    }

    fn audio_info(&self, bytes: Vec<u8>) -> Result<AudioInfo> {
        Ok(WorkerPool::audio_info(self, bytes)?)
    }

    fn audio_cover(&self, bytes: Vec<u8>, max_edge: u32) -> Result<(String, Vec<u8>)> {
        Ok(WorkerPool::audio_cover(self, bytes, max_edge)?)
    }
}

/// Decodes in this process. For tests only: it is the very thing the worker exists to avoid.
#[cfg(feature = "test-decoder")]
pub struct InProcessDecoder;

#[cfg(feature = "test-decoder")]
impl Decoder for InProcessDecoder {
    fn probe(&self, bytes: Vec<u8>) -> Result<(u32, u32)> {
        laniakea_worker::decode::probe(&bytes).map_err(failure)
    }

    fn thumbnail(&self, bytes: Vec<u8>, max_edge: u32) -> Result<(String, Vec<u8>)> {
        laniakea_worker::decode::thumbnail(&bytes, max_edge).map(|(_, _, mime, data)| (mime.to_owned(), data)).map_err(failure)
    }

    fn exif(&self, bytes: Vec<u8>) -> Result<Vec<ExifEntry>> {
        laniakea_worker::decode::exif(&bytes).map_err(failure)
    }

    fn audio_info(&self, bytes: Vec<u8>) -> Result<AudioInfo> {
        laniakea_worker::audio::info(&bytes).map_err(failure)
    }

    fn audio_cover(&self, bytes: Vec<u8>, max_edge: u32) -> Result<(String, Vec<u8>)> {
        laniakea_worker::audio::cover(&bytes, max_edge).map(|(_, _, mime, data)| (mime.to_owned(), data)).map_err(failure)
    }
}
