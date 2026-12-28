# Backup and restore

Status: **design, not built yet**. The copy an index gets before a migration (last section) is built. The open question is marked.

A backup is one encrypted file that holds the whole library, or the parts of it the user picks. It is made and restored from Settings, only on this computer (INV-S13).

## What goes in

"Everything" is the default: a 1:1 copy. The other choice is a list of switches.

| Switch | What it holds |
|---|---|
| App settings | The service's settings file, and the window's own: theme, view, shortcuts, language, custom themes |
| Public, structure | Its index: folders, tags, titles, order, marks, equalizers, thumbnails |
| Public, files | The files, and what waits in its trash |
| Private, structure | Its key header, its encrypted index and its sealed thumbnails |
| Private, files | Its sealed files, and its trash |
| Hidden, structure and files | The same as Private |

- Files need the structure they belong to, so turning files on turns structure on.
- A zone restored without its files shows them as missing, the way a file deleted from the Explorer does.
- The Hidden switches are always there and always read the same, whether or not that zone holds anything (INV-S6).
- What is left out on purpose: temporary files, logs, and the window's cache.

## Passwords

Making a backup asks for the **master password**, checked by the key guardian with the same delay and the same answer to any failure as an unlock.

The backup has a random key of its own, wrapped by a password through Argon2id, in the same kind of slot as `master.hdr`.

**Open question: which password opens it.** The proposal is the master password of the day the backup was made. The zones inside carry their key headers from that same day, so they need that password anyway, and there is one less to lose. The other choice, in the GDD (7.4), is a separate password for each backup.

In both cases the protected zones are copied **as they are, still encrypted**. They do not have to be open, none of their keys leaves the guardian, and whoever opens the backup file still cannot read them without their password.

## The file

```text
"LNKB" | version u16 | backup id [16] | password slot | sealed stream
```

- The stream is the STREAM construction of the file container (docs/crypto-format.md section 2), under its own label, so nothing about the content shows without the password: not a name, not which zones are in it. The size does show.
- Inside: a first record saying what was picked and which app version made it, then one record per file (path inside the library, size, times, bytes), then a manifest with the BLAKE3 hash of every file.
- It is written and read in 64 KiB blocks, so memory stays the same for a 1 GB and a 1 TB library (INV-R2).

## Making one

1. Check the master password, and the free space at the destination.
2. Take a consistent copy of each index the way a migration does, so the app can go on being used.
3. Write to `<name>.part` in the destination. A file that disappears or changes halfway is read again; if it cannot be read, the backup ends with an error that says how many, and is not presented as complete.
4. Read the whole file back and compare every hash. Only then does it get its final name.

It runs as a job with progress and can be cancelled. The destination may not be inside the library.

## Restoring

1. Pick the file and give its password. A damaged file or a wrong password changes nothing.
2. Read it whole and check every hash **before** writing anything.
3. Pick an empty folder. **A restore never writes over an existing library.**
4. Restore into a temporary folder beside it, check the hashes on disk, then rename it into place. A restore cut halfway leaves only that temporary folder.
5. The app switches to the restored library. App settings come back too if the backup has them.

The first-run wizard offers the same, for a new computer. A zone that was not in the backup is made new and empty. A path that would leave the folder is refused. A backup made by a newer version of the app is refused (INV-D3), and an older one is migrated after it is restored.

## Order of work

1. The file format and its streaming writer and reader, in `laniakea-crypto`, with tests for damage, cuts and wrong passwords.
2. Backup and restore in `laniakea-core`: create, back up, delete, restore, compare hashes.
3. The service calls and jobs, with the guardian checking the password.
4. The Settings screen and the first-run option.

## Before a migration (built)

When an update changes the format of an index, `crates/laniakea-core/src/migration.rs` first checks it, copies it and compares both (INV-D2). If any step fails, or folders or items are missing afterwards, the index goes back to what it was and the error is shown. The copy is overwritten as soon as the migration ends well: the Public index has names in the clear, and an old copy would keep those of files that later move to a protected zone. It covers the index, which is all a migration changes; it is not a backup.
