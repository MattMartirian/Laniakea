# Process isolation: the media worker and the key guardian

Status: design, not implemented. Order of work: the media worker first, then the key guardian.
Today everything runs in one process, the service (`laniakea-service`). `core/src/media.rs`
already says decoding moves out once keys live in the service (OD-17).

## Why

Two different risks, so two processes:

1. **Hostile files.** Decoders parse data nobody trusted. A bug in one must not reach keys, the
   index or the user's files. This is the media worker. It is the 0.1 blocker.
2. **Keys in a big process.** The service speaks HTTP, parses requests and runs decoders' neighbours.
   The fewer lines that can read zone keys, the better. This is the key guardian.

## 1. Media worker (`laniakea-worker`, a small binary crate)

**What it does.** Reads one file's bytes, returns its size, orientation and a JPEG thumbnail. Later
also video and audio metadata. It has no keys, no database, no network and no file paths.

**Protocol.** Over its own stdin and stdout, one request at a time, length-prefixed frames:

- request: a small JSON header (`op`: `probe` or `thumbnail`, `max_edge`, byte length) followed by the file's bytes;
- reply: a JSON header (`ok` with width, height, orientation, or an error code such as `unsupported`, `too_big`) followed by the JPEG bytes.

The service reads the file (or, for an encrypted zone, decrypts it) and feeds the bytes. The worker
never opens anything, so a decoder bug cannot be pointed at other files.

**Limits.**

- Windows: a job object with a process memory cap, one active process, `KILL_ON_JOB_CLOSE`, no UI
  access; the process runs with a restricted token. AppContainer is a later hardening step.
- Linux (later): `rlimit` plus `seccomp` allowing only read, write and memory calls.
- Every request has a deadline (the existing decode limits stay as a second line). On timeout, crash
  or a malformed reply, the service kills the worker, starts a new one and marks that file
  "not processable": a placeholder icon, never a retry loop. A file that crashed the worker twice is
  not tried again until its hash changes.

**Lifecycle.** The service starts the worker on demand and keeps a small pool (1 to 2) alive while
imports or listings need thumbnails; it stops them after a quiet period. `npm run desktop` still
starts everything, because the service starts the worker itself. The binary lives next to the
service executable (a sidecar in a release), and `cargo build` of the workspace builds it with the rest.

**No in-process fallback.** If the worker cannot start, thumbnails fail and the app says so. A fallback
that decodes in the service would remove the whole point.

**Steps (each a small commit).**

1. Protocol types and framing, with tests (no process yet).
2. The worker crate: decode, thumbnail and probe over stdin and stdout, with the current limits.
3. The service side: spawn, deadlines, kill and restart, "not processable" state.
4. Switch import, scan and thumbnails to the worker; remove the decoder calls from the service.
5. Windows job object and restricted token.
6. Tests: a malformed file, a decompression bomb and a worker killed mid-request; the app keeps going.

## 2. Key guardian (after the worker)

**What it does.** Holds zone keys in memory, derives them from the password (Argon2id), and does
encryption and decryption of file blocks for the service. The service never sees a zone key.

**Boundary.** Local IPC: a named pipe on Windows (ACL: current user only), a Unix socket with mode
0600 elsewhere. The service gets its connection token from the process that starts both, passed at
spawn and never written to disk. Narrow operations only: `unlock(zone, password)`, `lock(zone)`,
`lock_all`, `open(file id)` and `read_block`, `write_block`. Passwords reach the guardian once and
are wiped from the service's memory right after.

**Hygiene.** Keys are zeroized on lock and on exit, kept out of swap where the OS allows it, and the
guardian does not write core dumps.

**Open question (needs a decision before building).** The index is a SQLCipher database. If the
service opens it, the service holds that key, and a compromised service reads the index (names,
tags) though not file contents. Closing that gap means the guardian also owns the index connection,
which makes it much bigger. Recommendation: first version, the guardian holds content keys and the
service gets only the index key for the zones that are unlocked; revisit once the media worker is done.

## Non-goals

No network service, no remote key storage, no custom cryptography (only the audited crates already in
`laniakea-crypto`). Neither process adds telemetry or logs file names or keys.
