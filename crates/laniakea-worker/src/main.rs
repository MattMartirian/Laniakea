//! The media worker process: reads requests from stdin, answers on stdout, one
//! at a time, until stdin closes. It opens no files and no network; the bytes
//! it decodes come from the service. Nothing it prints names a file.

use std::io::{self, BufReader, BufWriter};
use std::process::ExitCode;

use laniakea_worker::{Failure, MAX_REPLY_PAYLOAD, MAX_REQUEST_PAYLOAD, Reply, Request, audio, decode, read_frame, write_frame};

fn answer(request: Request, bytes: &[u8]) -> (Reply, Vec<u8>) {
    match request {
        Request::Probe => match decode::probe(bytes) {
            Ok((width, height)) => (Reply::Probed { width, height }, Vec::new()),
            Err(failure) => (Reply::Failed { failure }, Vec::new()),
        },
        Request::Exif => match decode::exif(bytes).and_then(|entries| serde_json::to_vec(&entries).map_err(|_| Failure::Internal)) {
            Ok(json) => (Reply::Exif, json),
            Err(failure) => (Reply::Failed { failure }, Vec::new()),
        },
        Request::AudioInfo => match audio::info(bytes).and_then(|info| serde_json::to_vec(&info).map_err(|_| Failure::Internal)) {
            Ok(json) => (Reply::AudioInfo, json),
            Err(failure) => (Reply::Failed { failure }, Vec::new()),
        },
        Request::AudioCover { max_edge } => match audio::cover(bytes, max_edge) {
            Ok((width, height, mime, data)) => (Reply::Thumbnail { width, height, mime: mime.into() }, data),
            Err(failure) => (Reply::Failed { failure }, Vec::new()),
        },
        Request::Thumbnail { max_edge } => match decode::thumbnail(bytes, max_edge) {
            Ok((width, height, mime, data)) => (Reply::Thumbnail { width, height, mime: mime.into() }, data),
            Err(failure) => (Reply::Failed { failure }, Vec::new()),
        },
    }
}

fn main() -> ExitCode {
    let mut input = BufReader::new(io::stdin().lock());
    let mut output = BufWriter::new(io::stdout().lock());
    loop {
        let (request, bytes) = match read_frame::<_, Request>(&mut input, MAX_REQUEST_PAYLOAD) {
            Ok(Some(frame)) => frame,
            // The service closed our stdin: done.
            Ok(None) => return ExitCode::SUCCESS,
            // A broken or hostile peer: stop rather than guess where the next frame starts.
            Err(_) => return ExitCode::FAILURE,
        };
        let (reply, data) = answer(request, &bytes);
        // A reply that cannot be sent (too big) is reported as an internal failure, not dropped.
        let sent = write_frame(&mut output, &reply, &data, MAX_REPLY_PAYLOAD)
            .or_else(|_| write_frame(&mut output, &Reply::Failed { failure: Failure::Internal }, &[], MAX_REPLY_PAYLOAD));
        if sent.is_err() {
            return ExitCode::FAILURE;
        }
    }
}
