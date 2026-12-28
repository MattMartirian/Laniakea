# Encryption prototype report (Q-01, Q-02, Q-03, Q-06, Q-41)

Date: 2026-12-20. Code: `crates/laniakea-crypto` (the encryption core) and `crates/laniakea-prototype` (tests and benchmarks that did not ship; removed once 0.1 was closing, last present in commit `0dd930a`). Format details: [crypto-format.md](crypto-format.md).

## Summary

| Question | Result | Recommendation |
|---|---|---|
| Q-01 block encryption | Works, tested | STREAM (`aead-stream`, `StreamBE32`) over **XChaCha20-Poly1305**, **64 KiB** blocks |
| Q-02 key hierarchy | Works, tested | HKDF-SHA256 with fixed labels; XChaCha20-Poly1305 wrapping with ids as associated data |
| Q-03 Argon2id | Calibrated | **256 MiB, p = 4, t calibrated to ~1 s** (t ≥ 3); floor 64 MiB / t 3 / p 1; stored in the zone header |
| Q-06 SQLCipher | Compiles, canary clean, FTS5 works | Raw key, `temp_store = MEMORY`, `cipher_log_level = NONE` |
| Q-41 index in memory | Measured with 1 million items | Do not load the index; query on demand with keyset pagination |

All 29 tests pass, `cargo clippy` is clean, and no step needed a tool that was missing.

## Machine

Benchmarks ran on the development PC: AMD Ryzen 7 7700X (8 cores, 16 threads), 32 GB RAM, NVMe SSD, Windows 11. That is much faster than the reference machine (8 GB RAM, 4 cores, SSD). The Argon2id numbers were also taken with only 4 and 1 worker threads to approach the reference machine, but clock speed and memory bandwidth still differ: **run `argon2 4` again on a real 4-core machine before fixing the default**.

## Q-01: block encryption

Construction: each block is sealed on its own; the nonce holds a random prefix, the block number and a "last block" flag; the 48-byte header is the associated data of every block. The tests check that any changed byte, a cut at a block boundary or mid-block, an appended block, two swapped blocks, a block spliced from another file, a container swapped for another file's, and a thumbnail passed off as content are all rejected, and that reads at any offset return the right bytes.

In memory, one thread, 256 MiB:

| AEAD | Block | Encrypt MiB/s | Decrypt MiB/s | Size overhead | Random 4 KiB read (µs) |
|---|---|---|---|---|---|
| XChaCha20-Poly1305 | 64 KiB | 1145 | 1180 | 0.024% | 48 |
| XChaCha20-Poly1305 | 128 KiB | 1247 | 1207 | 0.012% | 88 |
| XChaCha20-Poly1305 | 256 KiB | 1187 | 1141 | 0.006% | 179 |
| XChaCha20-Poly1305 | 512 KiB | 1242 | 1166 | 0.003% | 337 |
| XChaCha20-Poly1305 | 1 MiB | 1285 | 1253 | 0.002% | 658 |
| AES-256-GCM | 64 KiB | 2064 | 1975 | 0.024% | 25 |
| AES-256-GCM | 256 KiB | 2055 | 1981 | 0.006% | 94 |
| AES-256-GCM | 1 MiB | 2039 | 1837 | 0.002% | 369 |

On disk, 1 GiB file, XChaCha20-Poly1305 (OS cache warm):

| Block | Write MiB/s | Read MiB/s | Open + first 1 MiB (ms) | Random seek + 64 KiB read (µs) |
|---|---|---|---|---|
| 64 KiB | 806 | 1119 | 1.6 | 215 |
| 128 KiB | 773 | 1138 | 1.4 | 353 |
| 256 KiB | 826 | 1217 | 1.4 | 378 |
| 512 KiB | 856 | 1222 | 1.5 | 429 |
| 1 MiB | 766 | 1225 | 1.3 | 1151 |

What the numbers say: throughput hardly depends on block size, while the cost of a seek grows with it. Even the slowest option decrypts at over 1 GB/s on one core, far above what a 4K video needs (about 10 to 15 MB/s), and a seek costs well under a millisecond against a 500 ms target.

**Recommendation: XChaCha20-Poly1305 with 64 KiB blocks** (now `Params::DEFAULT`).

- XChaCha20-Poly1305 is slower than AES-GCM here only because this CPU has AES instructions. It is constant time in software on every CPU (phones, ARM boards, cheap VPS), and its 192-bit nonce leaves 19 random bytes for the prefix instead of 7. The GDD already names ChaCha20-Poly1305.
- 64 KiB gives the cheapest seeks and the smallest memory per open file (INV-R2), at 0.024% size overhead. It is also the chunk size `age` uses. Files up to 256 TiB fit the 32-bit block counter.
- AES-256-GCM stays in the format as algorithm 2. It matters for OD-02: if decryption ever moves into the browser, WebCrypto has AES-GCM built in but not XChaCha20, which would then need WebAssembly (the Rust code compiles to it).

## Q-02: key hierarchy

Implemented as GDD 5.3 describes, with these choices:

- **Subkeys** use HKDF-SHA256 with a fixed label per purpose (`index-db`, `content-hash`, `file-content`, `file-thumbnail`). Labels are a closed list in the code (`SubkeyPurpose`), so nobody can add one by accident.
- **Wrapping** uses XChaCha20-Poly1305 with a random nonce, under a wrapping key derived from the parent with its own label (`password-slot`, `recovery-slot`, `master-slot`, `folder-key`, `file-key`). The associated data holds the format version, the label, and the ids of parent and child, so a wrapped key copied to another folder or file does not open. AES Key Wrap (RFC 3394) was considered and rejected because it cannot bind ids.
- **Format version and file id** are inside the associated data of every block and every wrapped key.
- **Zone header** with a password slot and a recovery slot. Tests cover: wrong password, recovery then new password (zone key unchanged, so nothing is re-encrypted, INV-D6), regenerating the recovery key, and that changing any byte of the zone id, KDF parameters or salt breaks the slot.
- Keys are zeroed when dropped (`zeroize`) and never printed.

## Q-03: Argon2id

Fixed parameters (time per derivation):

| m | t | p | 4 threads (ms) | 1 thread (ms) |
|---|---|---|---|---|
| 19 MiB | 2 | 1 | 13 | 13 |
| 64 MiB | 3 | 1 | 79 | 72 |
| 64 MiB | 3 | 4 | 37 | 74 |
| 256 MiB | 3 | 4 | 161 | 332 |
| 512 MiB | 3 | 4 | 322 | 695 |
| 1 GiB | 2 | 4 | 506 | 1024 |

Calibrated to 1 s:

| m | p | t with 4 threads | t with 1 thread |
|---|---|---|---|
| 64 MiB | 1 | 47 | 49 |
| 128 MiB | 4 | 54 | 20 |
| 256 MiB | 4 | **26** | **10** |
| 512 MiB | 4 | 12 | 4 |

**Recommendation**

- **Default: m = 256 MiB, p = 4, t calibrated to ~1 s at zone creation, never below 3.** 256 MiB is about 3% of the reference machine's RAM, leaves room for several unlocks at once, and still opens on a 1 GB VPS. On this PC that means t = 26; on the reference machine expect something like t = 8 to 15.
- **Absolute floor (enforced when creating a slot): m = 64 MiB, t = 3, p = 1.** That is RFC 9106's "memory-constrained" setting and above OWASP's minimum (19 MiB, t = 2).
- **Low-memory profile** (VPS, Docker): m = 64 MiB, calibrated t.
- **Ceiling (enforced when reading a header): 4 GiB, t = 64, p = 16**, so a forged header cannot make the service allocate terabytes or spin for hours.
- **Stored in the header**, next to the salt, and bound into the slot's associated data. A zone opens on any machine with enough memory; a slower machine just takes longer. If an unlock takes more than about 3 s (or less than 0.3 s), the app can offer "recalibrate", which rewrites only the password slot.
- **Memory is allocated fallibly**: on a machine without enough memory the unlock returns "not enough memory" instead of crashing the service, and the Argon2 memory is zeroed before it is freed.
- Calibration now fits a straight line (fixed cost plus cost per pass), which got every run within about 2% of 1 s; the first naive version undershot by half.

## Q-06: SQLCipher

- **Compiles on this PC**: SQLCipher 4.21.0 community, via `rusqlite 0.44` with `bundled-sqlcipher-vendored-openssl`, using Strawberry Perl and NASM 2.16.01. The first build takes about 7 minutes (OpenSSL); later builds are cached.
- **Gotcha:** it fails if Git Bash's own perl comes first on PATH (missing `Locale::Maketext::Simple`). Build from PowerShell or cmd, where `C:\Strawberry\perl\bin` wins. CI on Windows will need the same.
- **Raw key works**: `PRAGMA key = "x'<64 hex>'"` with the HKDF `index-db` subkey; a wrong key or no key gives "file is not a database".
- **Canary test passes**: 20,000 rows with a marked text (plus an FTS5 index and a trigram index), WAL mode, a large in-memory sort. While the connection is open, `index.db`, `index.db-wal` and `index.db-shm` contain no trace of the canary in UTF-8 or UTF-16, and none after closing either. A control test writes the same data to a plain SQLite file and the scanner does find it there, so the scanner works. `PRAGMA cipher_integrity_check` is clean.
- **FTS5 works inside the encrypted database**: accent-insensitive search (`cancion` finds `Canción`), prefix search, column filters, and the trigram tokenizer for substring search.
- **SQLCipher writes to stderr** when a key is wrong ("hmac check failed for pgno=1"). Harmless content, but INV-S15 says no logs we don't control: set `PRAGMA cipher_log_level = NONE` on every connection (done in the test).

## Q-41: index size and memory with 1 million items

Setup: one SQLCipher database, 1,000,000 items in 10 folders, 10,000 tags, 4 tags per item with skewed popularity, FTS5 on names.

| Measure | Value |
|---|---|
| Database file size | 257 MiB |
| Open + key + first query | 2 to 4 ms |
| First page of 100 (of 100,000 in a folder, by name), cold / warm | 0.1 to 0.5 ms / 0.03 ms |
| Next page by cursor (keyset) | 0.05 to 0.2 ms |
| Page by cursor in the middle of the folder | 0.04 ms |
| Same page with `OFFSET` | 5.3 ms (grows with depth) |
| FTS5 search, two words, all items | 5 to 25 ms |
| FTS5 prefix search, first 50 | 3 to 9 ms |
| 100 newest items with a tag in a folder (join) | 330 ms |
| Same, with a denormalized `(tag, folder, created, item)` index | 0.2 ms |
| Process memory during these queries | 14 MiB total, +2 MiB for the database |
| Loading every item row into memory instead | 0.4 s and +160 MiB |
| Bulk insert of 1M items with FTS and tags | 85 s (about 12,000 items/s) |

**Answer:** do not load a zone's index into memory when it is unlocked. Inside SQLCipher the names are ordinary text to SQLite, so it can sort and filter them with B-tree indexes; the encryption is per page and invisible to the query. Memory stays at the page cache size whatever the item count. Use keyset pagination (`WHERE (name, id) > (last name, last id)`, written as `name >= ? AND (name > ? OR id > ?)` so SQLite uses the index) and never `OFFSET`. For tag filters, keep a denormalized tag index; the plain join was 1,600 times slower. Every number here is well inside the GDD section 8 targets (50 ms search, 100 ms first page).

## Open risks and follow-ups

1. **Tags and the FTS tokenizer.** The default `unicode61` tokenizer splits `pelo_azul` and `autor:ana` at `_` and `:`. Since tags use underscores and namespaces, tag search should either use exact lookups in the tag tables (recommended) or an FTS table with `tokenchars '_:'`.
2. **Calibration is from a faster machine.** From a checkout of `0dd930a`, re-run `cargo run -p laniakea-prototype --release -- argon2 4` on a real 4-core, 8 GB machine before fixing the default.
3. **Concurrent unlocks.** Each unlock takes 256 MiB for about a second. The service should allow only a couple at once (this also limits brute force, Q-23).
4. **Hidden zone.** Since the hidden zone always exists (random key when unused), "Show hidden folder" always runs a real Argon2id, so timing matches. Its `zone.hdr` must have the same slots and sizes as a private zone so they look the same on disk.
5. **Key copies in memory.** Keys are zeroed on drop, but the AEAD crates keep expanded keys in their own structs, and nothing is locked against paging yet (`VirtualLock`, ARQ-11, Q-60).
6. **Never re-encrypt with the same file key.** The API does not stop a caller from encrypting new content under an old file key. The random nonce prefix makes a collision very unlikely, but the rule (new file key per edit) should be enforced in `laniakea-core`.
7. **Plaintext length** is visible from the file size (Q-05) and is only trustworthy after the last block authenticates (`verify_all`, or reading to the end).
8. **Dependency review.** The RustCrypto crates are widely used but their current versions (aead 0.6, chacha20poly1305 0.11, aes-gcm 0.11, argon2 0.6) are recent; `aead-stream` is small and should be part of the external review (OD-08). Add `cargo audit` and `cargo deny` to CI.
9. **Bulk import speed** (12,000 items/s with the default 2 MB page cache) is fine for a prototype; a larger cache during import should help and is worth measuring in 0.1.
10. **Not done here:** 24-word encoding of the recovery key (Q-04), the master key slot, BLAKE3 keyed hashes, and the backup format. The labels for them are reserved.

## How to run it

From PowerShell in a checkout of commit `0dd930a`, the last one with the prototype (not Git Bash, because of the perl issue above):

```powershell
cargo test --workspace --release
cargo run -p laniakea-prototype --release -- blocks
cargo run -p laniakea-prototype --release -- argon2 4
cargo run -p laniakea-prototype --release -- index
```

`--release` builds with optimizations; the benchmarks mean nothing without it.
