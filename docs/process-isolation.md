# Process isolation: the media worker and the key guardian

Status: the media worker is built and used by import, scan and thumbnails. The key guardian is built (`laniakea-guardian`) but nothing calls it yet, because protected zones are not in the service. Order of work: the media worker first, then the key guardian.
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

**Boundary.** The guardian's stdin and stdout, which are anonymous pipes only the service holds: no
other process can connect, so there is no name to guess and no token to keep. Same frames as the
media worker. Narrow operations only: `unlock(zone, password)`, `lock(zone)`,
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

## What exists now (guardian, first version)

`crates/laniakea-guardian`: the process, its protocol, a client and tests against the real process.

- `unlock` (zone header and password; the password arrives as the payload and is wiped), `lock`, `lock_all`.
- `new_file_key`: a random file key, wrapped by the zone key and bound to zone and file ids; the
  service stores the wrapped key in the index. Folder keys (the middle of the hierarchy) come later.
- `seal` and `open`: encrypt and decrypt a whole container with a wrapped file key. A wrong file id,
  stream or key, or a modified byte, is `corrupt`; nothing reveals which.
- `index_key`: the zone's SQLCipher raw key, so the service can open that zone's index. This is the
  first-version trade-off from the open question: the service holds the index key of unlocked zones, not
  the content keys.
- On Windows the guardian runs in its own job object (memory cap, one process, no UI access, killed when
  the service lets go). A guardian that times out, crashes or sends garbage is killed, which locks every
  zone, since the keys die with it.

Not done: wiring it into the service (needs protected zones in the library), keeping keys out of swap
(`VirtualLock`), no core dumps, and moving the index connection into the guardian.
