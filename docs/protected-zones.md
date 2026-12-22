# Protected zones (Private and Hidden): implementation plan

Status: **plan, waiting for the owner's answers** to the questions in section 3. Nothing here is built.
Sources: the GDD (sections 5.1 to 5.5, invariants INV-S1 to S15 and INV-D4, D6), `docs/crypto-format.md`,
`docs/process-isolation.md`, `docs/tags.md`. What exists: the crypto crate (zone header, wrapping, file
container, SQLCipher raw key), the key guardian process (unlock, lock, new file key, seal, open, index key)
and a prototype in the service (`prototype_zones.rs`) where Private and Hidden open with public test
passwords and are always empty.

## 1. The model in one page

- A zone is `public`, `private` or `hidden`. Public stays as it is. Private and Hidden are the same
  mechanism with a different visibility rule, so one implementation serves both.
- On disk, each protected zone is one folder with a random name, with `zone.hdr`, `index.db` (SQLCipher),
  `data/xx/<random>` and `thumbs/...`. Private and Hidden folders look the same (INV-S6).
- The guardian holds the zone key. The service holds, for an unlocked zone, its index key (the first-version
  trade-off in `process-isolation.md`) and never a content key. Content goes through `seal` and `open`.
- Unlock is per session (INV-S3). Starting the service unlocks nothing (INV-S2).

## 2. Steps

Each step is a few small commits, builds on the previous one, has its own tests and keeps the invariants
listed. After each one I report and you can stop or redirect.

1. **Registry of zones, no secrets.** A small file listing the zone folders (random names) so the
   service finds them. It must not say which is Hidden, and Private is shown locked from a separate list
   (OD-16). Keeps: INV-S5, S6.
2. **Create a zone.** Core can create a zone folder: header with a password slot and a recovery slot,
   an empty encrypted index. A creation flow in the service only for the local user. The recovery key is
   returned once, never stored. Keeps: INV-S4, S9.
3. **Wire the guardian into the service.** The service starts the guardian, `unlock` takes the password
   and wipes it, the session keeps the zone id, `lock` and `lock_all` really zeroize. Unlock failure takes
   the same time for a wrong password and for a missing zone (OD-16). Keeps: INV-S2, S3, S10, S6.
4. **Open the encrypted index.** `Library` opens a zone's SQLCipher index with the guardian's index key
   (cipher settings from `crypto-format.md` section 4), with the same queries as Public. A locked zone
   has no connection at all. Keeps: INV-S1, S5, R2.
5. **Import into a zone.** Files are sealed block by block through the guardian into `data/xx/<random>`,
   with a wrapped file key stored in the index; names, folders and tags live only in the index. Thumbnails
   are made in the worker from decrypted bytes and sealed too. Keeps: INV-S5, D4.
6. **Read from a zone.** Item listing, detail, thumbnails and file download decrypt on the fly, with
   `Cache-Control: no-store` and opaque ids. Memory stays bounded (a window of blocks). Keeps: INV-S11, R2.
7. **Lock cleans up.** Locking drops the connection, the thumbnail cache, the tag cache, the live events
   of that session and any open viewer; the UI purges what it holds. Keeps: INV-S10, S12, S7.
8. **Move between zones.** Public to protected encrypts, protected to Public decrypts, file by file,
   verified before the original is deleted; protected to protected only rewraps the key (INV-D6). Keeps:
   INV-D4, D6.
9. **Trash and delete inside a zone.** The zone's own encrypted trash, purged after 30 days. Keeps: INV-S5.
10. **Tags across zones (docs/tags.md part 2).** Tags are read from each unlocked zone; unify by name
    on unlock; pending changes for a locked zone are applied at its next unlock; a notice when a file moves
    to a more visible zone. Keeps: INV-S7.
11. **Recovery and password change.** Unlock with the recovery key, set a new password (rewrap only),
    regenerate the recovery key, a "test my recovery key" check. Keeps: INV-S9.
12. **Auto-lock and system events.** Lock on inactivity, on screen lock, sleep and Windows sign-out, and a
    panic action. Keeps: INV-S10.
13. **Remove the prototype.** Delete `prototype_zones.rs` and the public test passwords. Do this last.
14. **Tests that prove it.** A canary string in a file and a tag, then a scan of the whole library folder
    (and the OS temp folder) with the service stopped and with the zone locked; a wrong-password timing
    test; a kill test of the guardian while a zone is open.

## 3. Questions that decide the model

Recommendations are marked. Nothing irreversible is built before these are answered.

1. **Per-folder and per-file passwords (GDD 5.1, 5.3).** The GDD allows a password on any folder or
   file. Do them in this first round, or leave them for later and ship zone-level passwords first?
   Recommended: later. Zone passwords first; the key hierarchy already has room for folder keys.
2. **Reusing the app password.** Private and Hidden need their own password. May the creation flow let
   the user reuse another password, with a warning (as the GDD says), or never?
3. **Master key (GDD 5.3, 0.3).** One optional master password that opens everything. Build it now, or in
   the Hidden-zone release? Recommended: later; the format reserves a slot for it.
4. **Hidden zone from the start.** An earlier decision says the Hidden zone always exists from install,
   with a random key when unused, so "Show hidden folder" does the same work either way (OD-16). Confirm,
   and confirm that the Hidden zone is created on the first run, without asking.
5. **Auto-lock.** Which default? Recommended: lock a zone after 10 minutes without use, everything on
   screen lock or sleep, and an "never" choice that the user can pick. Per zone or one setting for all?
6. **Weak or short passwords.** Only warn (decided before), or enforce a minimum length for protected
   zones? Recommended: warn, and show how long the password takes to guess.
7. **Recovery key shape.** The GDD says 24 words. Spanish or English word list, and is a printed page and
   a typed check enough for the first version? Recommended: the English BIP39 list (fewer ambiguous words,
   audited crate), with "type the words again" at creation.
8. **Decrypt temporarily (GDD 5.7, OD-14).** Not part of this plan. Do you want it in this round?
   Recommended: no; it is the one place where readable data touches the disk, so it needs its own design.
9. **Backups of the zone header.** The GDD keeps a separate copy of the header for recovery. Where: next
   to the zone, or in the app settings folder? Recommended: next to the zone, under another random name.
