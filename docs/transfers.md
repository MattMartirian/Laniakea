# Transfers

Importing (copying or moving), moving files and folders between zones, and giving a folder or a file a password of its own or taking
it away work like a database transaction: either
everything arrives or nothing does. The code is in `crates/laniakea-core/src/transfer.rs`.

## Stages

1. **Write it down.** What is about to happen is stored in the index of the zone the files go to, and reaches the disk
   before the first copy. A protected zone's index is encrypted, so names and paths of what goes to it are not readable
   while it is locked. A folder called `.laniakea-transfer` in the library is the only outside sign, and says nothing
   about what was going where.
2. **Copy and verify.** Every file is copied, or sealed, checked against its original and flushed to the disk. No
   original is touched.
   Between two protected zones nothing is copied or opened: the sealed file gets a second name in the folder of the
   other zone (a hard link; a copy on a drive that has none) and only its key is wrapped again, by the key of that zone.
3. **Commit.** All the new items appear in the index in one step.
4. **Delete the originals**, only when moving. One that changed since it was copied, or cannot be deleted, stays where
   it is, and the user is told how many did.

## When something goes wrong

| What happens | Result |
| --- | --- |
| The app or the computer stops before the commit | The copies are removed when the library opens, and the app says the transfer was cancelled |
| It stops after the commit | The rest of the originals are deleted when the library opens, and the app says it was completed |
| The zone it was going to is locked at that point | The app says there is something to sort out, and does it when the zone is unlocked |
| The zone is locked during the transfer | It is called off and undone |
| A file cannot be read or sealed | It is called off and undone; the app names the file and offers to repeat without what cannot go |
| The disk fills up | It is called off and undone |
| The user cancels it before the commit | It is called off and undone |

Locking for inactivity, or because the screen locked, waits while files go to or from a protected zone. Locking by hand,
or because the computer sleeps, does not. A paused transfer is not waited for: it could keep the zones open for ever.

Version 0.1 did not work this way, so a cut could leave copies behind. The first time a library of an earlier version is
opened, and each of its zones is unlocked, what nobody can use is deleted: copies that were not finished, encrypted files
the index does not name (their key is only there), and thumbnails of items that are gone (`leftovers.rs`).

## Pausing and cancelling

Every task in the list can be paused, resumed and cancelled, also in the middle of a big file. The work asks whether to
go on before every piece it copies (`crates/laniakea-core/src/watch.rs`), and that question is not answered while it is
paused.

- A transfer can be stopped until the commit. After it only the originals are left to delete, so the buttons go away.
- Deleting and exporting are not transactions: they stop where they are, and what was done stays done. The half of a
  copy that was being exported is wiped.
- There is one transfer at a time, so the ones that come after a paused one wait for it. They can be cancelled meanwhile.
- A backup is refused while something is paused, because it needs the files to stay still.
- Closing the app with a task paused is like closing it with one running: it is undone at the next opening.

## Space

Before an import or a move between zones starts the app compares the room it needs with the free space, and does not
start if it does not fit. Moving needs room for a second copy, because the originals stay until the end; only importing
to Public from the same drive and moving between protected zones do not. Above 5 GB the app says how much it will take and asks first.
