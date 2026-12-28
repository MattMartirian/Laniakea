//! The key guardian process: reads requests from stdin, answers on stdout, one at a
//! time, until stdin closes. It opens no files and no network. Its keys live only in
//! this process, in memory that does not reach the disk, and are wiped when it ends. Nothing it prints names a file or a key.

use std::io::{self, BufReader, BufWriter};
use std::process::ExitCode;

use laniakea_guardian::memory::{self, LockedMemory};
use laniakea_guardian::service::Guardian;
use laniakea_guardian::{Failure, MAX_PAYLOAD, Reply, Request, read_frame, write_frame};
use zeroize::Zeroizing;

#[global_allocator]
static MEMORY: LockedMemory = LockedMemory::new();

fn main() -> ExitCode {
    memory::no_dumps();
    memory::lock_stack();
    // Passwords and files are worked on by several threads. Should it fail, they are the ones there would be by default.
    let _ = rayon::ThreadPoolBuilder::new().start_handler(|_| memory::lock_stack()).build_global();
    serve()
}

#[inline(never)]
fn serve() -> ExitCode {
    let mut input = BufReader::new(io::stdin().lock());
    let mut output = BufWriter::new(io::stdout().lock());
    let mut guardian = Guardian::new();
    loop {
        let (request, payload) = match read_frame::<_, Request>(&mut input, MAX_PAYLOAD) {
            Ok(Some(frame)) => frame,
            // The service closed our stdin: done, and the keys go with the process.
            Ok(None) => return ExitCode::SUCCESS,
            // A broken or hostile peer: stop rather than guess where the next frame starts.
            Err(_) => return ExitCode::FAILURE,
        };
        let (reply, data) = guardian.handle(request, Zeroizing::new(payload));
        let sent = write_frame(&mut output, &reply, &data, MAX_PAYLOAD)
            .or_else(|_| write_frame(&mut output, &Reply::Failed { failure: Failure::Internal }, &[], MAX_PAYLOAD));
        if sent.is_err() {
            return ExitCode::FAILURE;
        }
    }
}
