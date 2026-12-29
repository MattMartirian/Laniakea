# Encrypted formats, version 1

Status: **frozen** (OD-02 and OD-03, 2026-12-28). It is what version 0.1.0 wrote, so nothing had to be encrypted again. A change to anything here is a new version of the format, and this one stays readable. Every number in this file is little endian unless it says otherwise. The code that implements it is `crates/laniakea-crypto`.

All primitives come from RustCrypto crates (INV-S8): `chacha20poly1305`, `aes-gcm`, `aead-stream`, `argon2`, `hkdf`, `sha2`. Nothing in this format is a new primitive.

## 1. Keys

Every key is 32 random bytes from the operating system (`getrandom`), or the output of Argon2id or HKDF-SHA256.

```text
password --Argon2id(salt, m, t, p)--> slot KEK --wrap(password-slot)--> zone key
recovery key (32 random bytes) ---------------wrap(recovery-slot)--> zone key
zone key   --wrap(folder-key)--> folder key --wrap(file-key)--> file key
zone key   --HKDF(index-db, zone id)--> SQLCipher raw key
zone key   --HKDF(content-hash, zone id)--> BLAKE3 keyed-hash key (reserved, Q-05)
file key   --HKDF(file-content | file-thumbnail, alg || file id)--> container key
master key --wrap(master-slot)--> zone key (zone header, slot 0x03)
password --Argon2id--> master KEK --wrap(password-slot)--> master key (master.hdr)
```

### 1.1 Subkeys (HKDF-SHA256)

`subkey = HKDF-SHA256(salt = none, ikm = parent key, info = len(label) || label || context, L = 32)`

`len(label)` is one byte. Labels:

| Purpose | Label | Context |
|---|---|---|
| SQLCipher raw key | `laniakea/v1/subkey/index-db` | zone id (16) |
| Content hash key | `laniakea/v1/subkey/content-hash` | zone id (16) |
| Content stream | `laniakea/v1/subkey/file-content` | algorithm id (1) ‖ file id (16) |
| Thumbnail stream | `laniakea/v1/subkey/file-thumbnail` | algorithm id (1) ‖ file id (16) |
| Backup stream | `laniakea/v1/subkey/backup` | algorithm id (1) ‖ backup id (16) |

### 1.2 Wrapping

A wrapped key is 72 bytes: `nonce (24) || XChaCha20-Poly1305(wrapping key, nonce, key) (32 + 16)`.

- `wrapping key = HKDF-SHA256(ikm = KEK, info = len(label) || label)`, with one of the labels `laniakea/v1/wrap/{password-slot, recovery-slot, master-slot, folder-key, file-key, backup-slot}`.
- `nonce` is 24 random bytes per wrap.
- Associated data: `"LNKW" || format version (u16) || len(label) || label || context`. The context holds the ids of the parent and the child (and, for password slots, the KDF parameters and salt), so a wrapped key does not open in another place.

Subkey labels and wrapping labels are separate sets, so a data key can never equal a wrapping key.

## 2. File container

Used for file contents and thumbnails. One container per stream.

```text
offset size
0      4   magic "LNKF"
4      2   format version (1)
6      1   algorithm: 1 = XChaCha20-Poly1305, 2 = AES-256-GCM
7      1   block size as log2, 14..=22 (default 16 = 64 KiB)
8      1   stream kind: 1 = content, 2 = thumbnail, 3 = backup
9      16  file id
25     19  nonce prefix (XChaCha: 19 random bytes; AES-GCM: 7 random bytes then 12 zero bytes)
44     4   reserved, zero
48     ... blocks
```

Blocks follow the STREAM construction (Hoang, Reyhanitabar, Rogaway and Vizár, 2015), as `StreamBE32` in `aead-stream`:

- Block `i` holds plaintext bytes `[i * B, (i + 1) * B)`. Every block but the last holds exactly `B` bytes; the last holds `0..=B` bytes. An empty file is one empty last block.
- `nonce(i) = nonce prefix || i (u32, big endian) || last flag (1 byte: 1 for the last block, else 0)`.
- `sealed block = AEAD(container key, nonce(i), associated data = the 48 header bytes, plaintext)`, which is the ciphertext plus a 16-byte tag.
- Block `i` starts at byte `48 + i * (B + 16)`.

A reader derives the block count from the file length: `n = ceil((len - 48) / (B + 16))`, which must be at least 1, and the last sealed block must be at least 16 bytes. The plaintext length is `len - 48 - 16 n`. It can be trusted once the last block authenticates.

Rule for writers: a file key encrypts one plaintext, once. Editing a file creates a new file key and a new file id.

A file that goes from one protected zone to another keeps its container, its id and its key; the key is only wrapped again, by the key of the new zone (context `zone id || file id`). Whoever kept the old zone's key and an old copy of its index can therefore still open that file, as they could before it moved.

## 3. Zone header (`zone.hdr`)

```text
"LNKZ" | version u16 | zone id [16] | slot count u8 (1..=8) | slots
password slot: 0x01 | m_kib u32 | t u32 | p u32 | salt [16] | wrapped zone key [72]
recovery slot: 0x02 | wrapped zone key [72]
master slot:   0x03 | wrapped zone key [72]
```

- Password slot: `KEK = Argon2id v1.3(password, salt, m_kib, t, p, output 32 bytes)`, context `zone id || 0x01 || m_kib || t || p || salt`.
- Recovery slot: `KEK = recovery key`, context `zone id || 0x02`.
- Master slot: `KEK = master key M`, label `master-slot`, context `zone id || 0x03`. A zone with no password of its own has only this slot (and later a recovery slot).
- Readers refuse `m_kib > 4 GiB`, `t > 64`, `p > 16` before doing any work. Writers refuse anything below `m = 64 MiB, t = 3`.

## 3.1 Master header (`master.hdr`)

```text
"LNKM" | version u16 | master id [16] | slot count u8 (1) | password slot
password slot: 0x01 | m_kib u32 | t u32 | p u32 | salt [16] | wrapped master key [72]
```

Same password slot as a zone, with context `master id || 0x01 || m_kib || t || p || salt`. The master key M is
32 random bytes made by the app and stored only in this wrapped form; the master password is always the user's.
Changing it rewraps M and touches no zone. The same limits on `m`, `t` and `p` apply.

## 4. Index database

Each protected zone has an SQLCipher 4 database. It is opened with the raw key from 1.1 (`PRAGMA key = "x'<64 hex digits>'"`), which skips SQLCipher's own PBKDF2. Required settings on every connection, before anything else:

```sql
PRAGMA cipher_log_level = NONE;   -- no SQLCipher messages on stderr (INV-S15)
PRAGMA key = "x'...'";
PRAGMA temp_store = MEMORY;       -- no temporary files
PRAGMA journal_mode = WAL;
PRAGMA secure_delete = ON;
```

## 5. Backup file

```text
"LNKB" | version u16 | backup id [16] | m_kib u32 | t u32 | p u32 | salt [16] | wrapped backup key [72] | container
```

`KEK = Argon2id v1.3(password, salt, ...)`, label `backup-slot`, context `backup id || m_kib || t || p || salt`. The backup key is 32 random bytes made for that one file. The container (section 2) is of kind 3, its file id is the backup id, and its offsets count from the end of this header. The limits on `m`, `t` and `p` are those of section 3. What the stream holds is described in [backup.md](backup.md).

## 6. Examples

[crypto-format-examples.json](crypto-format-examples.json) has one of each: a master header, a zone header, wrapped file keys, five file containers and a backup, with the passwords, keys and contents that go with them. They let another program check that it reads the format well. They were made from this document alone, with other libraries (libsodium, the reference Argon2 and OpenSSL), and a test opens them. Their keys, ids, salts and nonces are bytes that count up, and never belonged to anybody.

## 7. Versioning

Every format starts with a magic and a version, and the version is inside the associated data of everything that format protects. A reader that finds a newer version stops and reports it (INV-D3).
