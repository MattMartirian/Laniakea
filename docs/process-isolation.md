# Process isolation: the media worker and the key guardian

Status: both are built and in use. The media worker (`laniakea-worker`) serves import, scan, thumbnails, camera data and
songs; the key guardian (`laniakea-guardian`) opens the protected zones and makes and opens backups. The service
starts both, from next to its own executable. What is left is at the end of each part. The sections below keep the
reasons and the design.

## Why

Two different risks, so two processes beside the service (`laniakea-service`):

1. **Hostile files.** Decoders parse data nobody trusted. A bug in one must not reach keys, the
   index or the user's files. This is the media worker.
2. **Keys in a big process.** The service speaks HTTP, parses requests and runs decoders' neighbours.
   The fewer lines that can read zone keys, the better. This is the key guardian.

## 1. Media worker (`laniakea-worker`, a small binary crate)

**What it does.** Reads one file's bytes, returns its size, orientation and a thumbnail, the camera
data of a photo, or the tags, cover and waveform of a song. It has no keys, no database, no network and no file paths.

**Protocol.** Over its own stdin and stdout, one request at a time, length-prefixed frames:

- request: a small JSON header (`op`: `probe` or `thumbnail`, `max_edge`, byte length) followed by the file's bytes;
- reply: a JSON header (`ok` with width, height, orientation, or an error code such as `unsupported`, `too_big`) followed by the JPEG bytes.

The service reads the file (or, for an encrypted zone, decrypts it) and feeds the bytes. The worker
never opens anything, so a decoder bug cannot be pointed at other files.

**Limits.**

- Windows: a job object with a process memory cap, one active process, `KILL_ON_JOB_CLOSE`, no UI
  access. Not done yet: a restricted token, and AppContainer after it.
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

## 2. Key guardian

**What it does.** Holds zone keys in memory, derives them from the password (Argon2id), and does
encryption and decryption of file blocks for the service. The service never sees a zone key.

**Boundary.** The guardian's stdin and stdout, which are anonymous pipes only the service holds: no
other process can connect, so there is no name to guess and no token to keep. Same frames as the
media worker. Narrow operations only: `unlock(zone, password)`, `lock(zone)`,
`lock_all`, `open(file id)` and `read_block`, `write_block`. Passwords reach the guardian once and
are wiped from the service's memory right after.

**Hygiene.** Keys are zeroized on lock and on exit. Keeping them out of swap and out of crash dumps is still to do.

**Trade-off of this version.** The index is a SQLCipher database. If the
service opens it, the service holds that key, and a compromised service reads the index (names,
tags) though not file contents. Closing that gap means the guardian also owns the index connection,
which makes it much bigger. For now the guardian holds the content keys and the service gets only the index key of
the zones that are unlocked.

## Non-goals

No network service, no remote key storage, no custom cryptography (only the audited crates already in
`laniakea-crypto`). Neither process adds telemetry or logs file names or keys.

## What exists now (guardian)

`crates/laniakea-guardian`: the process, its protocol, a client and tests against the real process.

- `unlock` (zone header and password; the password arrives as the payload and is wiped), `lock`, `lock_all`.
- `new_file_key`: a random file key, wrapped by the zone key and bound to zone and file ids; the
  service stores the wrapped key in the index. Folder keys (the middle of the hierarchy) come later.
- `seal` and `open`: encrypt and decrypt a small container (a thumbnail) with a wrapped file key. A wrong file id,
  stream or key, or a modified byte, is `corrupt`; nothing reveals which.
- `seal_begin`, `seal_more`, `seal_end`: the same for the content of a file, which comes in pieces of 1 MiB. The nonces and
  the count of blocks stay in the guardian, so the service cannot make it use one twice. Locking the zone ends it.
- `open_blocks`: decrypts some consecutive blocks of a file's content, for reading it in order or from any place. No message
  is over 32 MiB, so a file never goes whole through the pipe.
- `index_key`: the zone's SQLCipher raw key, so the service can open that zone's index. This is the
  trade-off above: the service holds the index key of unlocked zones, not
  the content keys.
- On Windows the guardian runs in its own job object (memory cap, one process, no UI access, killed when
  the service lets go). A guardian that times out, crashes or sends garbage is killed, which locks every
  zone, since the keys die with it.

Not done: keeping keys out of swap (`VirtualLock`), no core dumps, and moving the index connection into the
guardian.
