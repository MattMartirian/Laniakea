# Protected zones (Private and Hidden)

Status: built and tested, including the first-run wizard (see "First-run setup" below). There is no recovery
key and there will not be one (decided 2026-12-22). Built: the registry, the master key and zone headers with copies, the
guardian opening and locking zones per session, the encrypted index, import, reading, locking that clears
everything on screen and in memory, moving between zones (the copy is verified before the original goes; from one
protected zone to another the file goes as it is and only its key is wrapped again), a trash of its own per zone, renaming and titling, tags in each zone's index (listed together, renamed, deleted and recoloured
across the zones a session has open, colours caught up after an unlock), changing the master password, giving a
zone its own password or taking it away, and a test that scans the whole library after a lock for any trace.
Folders and files with a password of their own are sections 5 and 6. Everything listed in this document is now built except what section 4
names.
Sources: the GDD (sections 5.1 to 5.5, invariants INV-S1 to S15 and INV-D4, D6), `docs/crypto-format.md`,
`docs/process-isolation.md`, `docs/tags.md`. What exists: the crypto crate (zone header, wrapping, file
container, SQLCipher raw key), the key guardian process (unlock, lock, new file key, seal, open, index key)
and the service that ties them together (`protected.rs`, `open_zones.rs`).

## 1. The model in one page

- A zone is `public`, `private` or `hidden`. Public stays as it is. Private and Hidden are the same
  mechanism with a different visibility rule, so one implementation serves both.
- On disk, each protected zone is one folder with a random name, with `zone.hdr`, `index.db` (SQLCipher),
  `data/xx/<random>` and `thumbs/...`. Private and Hidden folders look the same (INV-S6). They are marked so that the
  search index of Windows does not read them.
- The guardian holds the zone key. The service holds, for an unlocked zone, its index key (the first-version
  trade-off in `process-isolation.md`) and never a content key. Content goes through `seal` and `open`.
- Unlock is per session (INV-S3). Starting the service unlocks nothing (INV-S2).

## 2. Steps

The order it was built in, kept for its reasons. Not built: anything about a recovery key (dropped, see "No recovery")
and locking when the screen locks or the computer sleeps.

1. **Registry of zones, no secrets.** `zones.json` at the library root lists each protected zone's kind
   and its random folder name, so the service finds them. The Hidden zone is in every library, so naming it
   here reveals nothing (OD-16). It holds no key, name or count. Keeps: INV-S5, S6.
2. **Master key and zones.** The `master` slot, `master.hdr`, and the first-run setup in core. Core can create a zone folder: header with a password slot and a recovery slot,
   an empty encrypted index. A creation flow in the service only for the local user. The recovery key is
   returned once, never stored. Keeps: INV-S4, S9.
3. **Wire the guardian into the service.** The service starts the guardian, `unlock` takes the password
   and wipes it, the session keeps the zone id, `lock` and `lock_all` really zeroize. Unlock failure takes
   the same time for a wrong password and for a missing zone (OD-16): at least 700 ms, and always the work of
   checking two passwords, because on a slow computer that alone takes longer. Keeps: INV-S2, S3, S10, S6.
4. **Open the encrypted index.** `Library` opens a zone's SQLCipher index with the guardian's index key
   (cipher settings from `crypto-format.md` section 4), with the same queries as Public. A locked zone
   has no connection at all. Keeps: INV-S1, S5, R2.
5. **Import into a zone.** Files of any kind and size are sealed block by block through the guardian into `data/xx/<random>`,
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
    to a more visible zone (built, see below). Keeps: INV-S7.
11. **Recovery and password change.** Unlock with the recovery key, set a new password (rewrap only),
    regenerate the recovery key, a "test my recovery key" check. Keeps: INV-S9.
12. **Auto-lock and system events.** Lock on inactivity, on screen lock, sleep and Windows sign-out, and a
    panic action (built). Sleep and screen lock are two settings, both on by default; the end of the session always
    locks. With the screen locked, a transfer to or from a protected zone ends before its zone locks, unless the user
    comes back first; until then its key stays in memory. Sleep does not wait: the transfer is called off and undone
    (docs/transfers.md). Inactivity is counted twice: by the window, which clears the screen on time, and by the service,
    from what the window reports (`/api/activity`, every 10 seconds at most while it is used), so the zones lock and
    their keys are wiped even if the window hangs. Keeps: INV-S10.
13. **Remove the prototype.** Delete `prototype_zones.rs` and the public test passwords. Do this last.
14. **Tests that prove it.** A canary string in a file and a tag, then a scan of the whole library folder
    (and the OS temp folder) with the service stopped and with the zone locked; a wrong-password timing
    test; a kill test of the guardian while a zone is open.

## 3. Decisions (the owner, 2026-12-22)

1. **Per-folder and per-file passwords:** the logic is built now (key hierarchy and slots), but a
   password exists only when the user explicitly gives one. Nothing is protected on its own.
2. **Reusing a password:** allowed, no warning.
3. **Master key:** built now. One master password is **mandatory**.
4. **First run:** a setup wizard asks for the master password, and optionally a separate password for
   Private and for Hidden. A zone with no password of its own opens with the master. The Hidden zone
   **exists in every library from the first run** (this answers OD-16: its existence is not a secret,
   only its contents are). Later there will also be an app-access password, which guards the app and
   encrypts nothing. The master password is made in the wizard (see "First-run setup"); there are no test passwords left.
5. **Auto-lock:** only after a time without activity, and only if the user turns it on. Otherwise a zone locks when the
   user locks it, with the panic action, and when the app closes.
6. **Weak passwords:** a warning only. Even one letter is accepted.
7. **Recovery key:** none. See "No recovery" below.
8. **Decrypt temporarily:** not before 0.1 is closed.
9. **Header copy:** my choice, see "Header copies" below.

**Secrets never enter git.** No password, key, recovery material, zone header or index may be committed,
not even as a test fixture. Tests create their own in a temporary folder with throwaway passwords. The
repository `.gitignore` blocks `*.hdr`, key and recovery files and `zones.json` as a second line.

### How the master password fits the format

- **The master password is always the user's.** The user chooses it in the first-run wizard; the app never
  makes one up. (Until the wizard existed, development builds set up `master` on their own; that is gone.) The "random master key" below is not a
  password: it is an internal 32-byte key, the usual way to let several passwords open the same thing, and
  it is always stored wrapped by the user's own password, so without that password nobody has it.
- A random **master key M** wraps, in a slot of each zone's header, that zone's key. M itself is stored
  wrapped by the master password (and later by the recovery key) in a small `master.hdr` at the library
  root. Its existence is not a secret: every library has a master password.
- A zone with its own password has a password slot too. Either one opens the zone: its own password
  alone, or the master (through M). Changing the master password rewraps M only.
- Per-folder and per-file passwords add a slot to that folder's or file's key, wrapped by the given
  password and by M (GDD 5.3). A folder or file without one inherits its container.
- This needs a new slot type (`master`) in the zone header (`crypto-format.md` section 3) and the
  master header; both are in step 2.

### Header copies

Each header (`master.hdr` at the library root, `zone.hdr` in each zone folder) is written twice: the
original, then a copy next to it as `<name>.bak`. A header holds only wrapped keys and Argon2id settings,
so the copy gives an attacker nothing more than the original. I chose a fixed name over a random one: a
random name hides nothing from someone who can read the disk (the magic bytes identify a header), and a
fixed one makes recovery dependable. Both files are replaced with a temporary file and a rename, the
original first, so at every moment at least one is whole. When the original is missing or does not
authenticate as a header, it is restored from the copy.

### Master password and single zones (setting)

"Unlock all" always takes the master password. A setting (Settings, Security, default on) says whether the
master password may **also** open a single zone, folder or file from its own prompt. It is a service-side
policy saved in the service config, not a change to the headers: the master slot must stay so that
"Unlock all" works. So it shapes how the app is used, it is not a cryptographic wall: whoever knows the master
password can still press "Unlock all" and open everything. A real wall for one zone would be a zone marked
"independent" (own password required, no master slot); that is not built.

### Taking files out (the owner, 2026-12-28)

Dragging files of a protected zone past the edge of the window, like "Export decrypted copy", writes readable copies to a
folder the user picks. The drag warns about it first; the warning can be turned off in it or in Settings, Security. The
webview's own ways out are closed: it drags no picture, and its menu, with "Save image as", never opens on one.

### The window in the background

While something protected is open and another window is in use, the content is covered (Settings, Security; on unless
turned off). Minimizing from the app's own button covers first, because Windows keeps the last picture of the window for
the taskbar. It is a curtain and not a lock: nothing closes, sound goes on, and a program that takes screenshots while the
window is in use still sees everything.

### No recovery (the owner, 2026-12-22)

There is no recovery key and no recovery mechanism of any kind. The first-run wizard's master
password step shows an unmissable warning and require explicit consent: the master password has to be
remembered or written down elsewhere, it is needed to change other passwords, load backups and prove it is the
owner, and if it is forgotten nothing can recover it and the data stays encrypted for ever. The wizard is built and does this.

## First-run setup (the wizard)

The wizard opens by itself when the service has no library configured, or when the configured library has no
master password yet. It cannot be closed until it is done. It lives in `ui/src/components/wizard/`, and
`Ctrl + Alt + W` opens a visual-only copy of it (devtools builds only) that calls the service for nothing and
writes nothing.

What the service does (`crates/laniakea-service/src/setup.rs`, routes in `api.rs`):

- `POST /api/setup/check {path}` looks at a folder and changes nothing: it is empty (or missing, or an
  unfinished library of ours), writable (a probe folder with a file in it is made and removed in the folder, or in the nearest
  existing parent; a folder, because a normal user can make folders but not files in a drive root), and has at least 1 GiB free.
- `POST /api/setup {path, masterPassword, privatePassword?, hiddenPassword?, masterUnlocksSingle}` re-checks
  all of that, creates the library, runs the zone setup in the key guardian (see above) and only then writes the
  service's settings file. A zone without its own password opens with the master.
- Both calls are refused with `already_set_up` once the library has a master password, and only one setup runs
  at a time. They need the session cookie like every other call.
- On any failure what the call created is removed: the whole folder if it did not exist, else what is inside
  an empty one. An unfinished library from an interrupted run is left in place so the next try can finish it.
  The settings file is written last, so a crash leaves a first run, never a half-configured app.
- Passwords reach the service as JSON, are moved at once into `Zeroizing` buffers, go to the guardian once and
  are wiped. Errors are short codes with no path content or secret. Nothing is logged. The UI drops its copies
  after creation (JavaScript cannot overwrite a string, so it only drops the references).

What the UI applies after a successful setup: the Hidden zone in the folder list, the lock badge, the auto-lock
time (`laniakea.autoLockMinutes`, enforced by `lib/state/autolock.svelte.ts`, also in Settings, Security), and
the language and theme chosen on the last screen. `masterUnlocksSingle` goes with the setup call.

Other changes that came with it:

- The development auto-setup with the password `master` is gone. A development build can run against a
  throwaway home to try a clean first run: `$env:LANIAKEA_HOME = 'C:\temp\lk-test'; npm run desktop`
  (release builds ignore the variable).
- `POST /api/library` only opens a library that already exists and is set up, so a folder can no longer become a
  library nobody can unlock. A new library comes only from the wizard. It takes the library's own folder or the one
  that holds a `Library` or `Laniakea` subfolder. Settings ("Use another folder") and the wizard use it.
- When the configured library is not where it was (it moved, or its drive is not connected) nothing is made in its
  place. The status call says where it was (`lost`) and the wizard starts by asking for its new folder, or to try again.
  The same page is one click from the welcome, for a library brought from another computer.

Tests: `setup.rs` (folder checks, creation, a second setup refused, cleanup on failure, an unfinished library
finished, empty passwords refused) and `tests/first_run.rs`, a clean install over HTTP: no settings, the check,
a bad request, the real setup, setup closed, every zone opening with the chosen password, no password anywhere
on disk, and a restart that remembers.

## 3b. The trash screen

A trash screen (header button, then one tab per zone) lists what was deleted, newest first, one line each: a
thumbnail, the file's usual data, where it was, when it was deleted and when it goes for good, and two buttons,
Restore and Delete for good (the second asks once more on the line). "Empty trash" works per zone.

- **Locked zones.** A zone's trash is read through its open index, so it has a tab only while the zone is open
  and the service answers 404 for a locked one, the same as for a zone that does not exist. Nothing about a
  locked trash leaks (no names, counts or thumbnails).
- **What an entry keeps.** Public stores the deleted item's note and its original folder path in the trash row;
  a deleted folder is one line with its whole subtree in that note. A zone folder is one line too, with one
  hidden child entry per item (`parent_entry`), which restore and purge follow. Restoring keeps the original ids
  and tags, brings the file back to its folder, and makes the folders again if they are gone. A name that is
  taken becomes "name (2)".
- **Thumbnails.** Public thumbnails are made from the trashed file and cached next to it (`trash/<entry>.thumb`,
  removed with the entry). A zone's come from its sealed thumbnail, opened through the guardian.
- **Delete for good, per zone.** Settings, Behavior has one switch per zone. The setting lives in the
  service's own settings file and the delete job reads it itself, so no view can get around it. A final delete
  is always confirmed, with its own wording, and the "don't ask again" box does not apply to it. In the root,
  which lists several zones, the confirmation says some of them may delete for good.
- **Endpoints.** `GET /api/trash?zone=`, `GET /api/trash/thumb?zone=&id=`, `POST /api/trash/restore`,
  `/purge` and `/empty`, and `POST /api/delete-policy`. `GET /api/status` includes `permanentDelete`.

## 3c. Moving to a more visible zone

Moving a file out of Public leaves nothing readable of it: the sealed copy and its row reach the disk first, then
the original and its thumbnail are overwritten and deleted, and Public's index drops the name (`secure_delete`, and
its log is emptied at once). A tag that only the moved files used goes from Public too, unless the user keeps it in
the tag manager. A drive that remaps blocks (an SSD) may still hold old ones that no program can reach. No API answer
may be cached by the window. Changing library closes every zone for every session and wipes the guardian first.

Items and whole folders move with `POST /api/jobs/move`. Inside a zone it is a change in the index (and a rename in
Public), done at once: the answer has the `result`. Between zones the files are copied and the originals deleted
([transfers.md](transfers.md)), so it runs as a job and `POST /api/jobs/move/result` tells what it did once it ends. A
move between zones makes new items and folders, so the result has, for each one, its old and new id, both zones, the
folder it came from, its tags (a folder's are those of the files inside) and the tags the target zone did not have
before (`newTags`). A folder of Public is read from the disk again first, so what was added from the Explorer goes too,
and the small-picture files Windows leaves in a folder are wiped with it. When something with tags goes to a more
visible zone (Hidden, then Private, then Public), the app says so ("Moved 2 items to Public. Their tags are now visible there: ...") with an Undo button for about 10 seconds.
Undo (`POST /api/jobs/move/undo`) moves everything back to its folder and then forgets, in the target zone, the
tags that move had created if no file there uses them, so taking a move back leaves no tag name behind. It only
reaches zones the session has open; a locked one answers 404 as always. A tag that was already there, or that a
file still uses, is never removed.

## 3d. Tags renamed while a zone is locked

Renaming a tag changes it in Public and in every open zone that has it. A locked zone cannot be read, so the
change is kept for it: each **open protected zone that held the tag** writes a row in its own encrypted index
(`tag_renames`: old name, new name, time, and the zones that already followed). The Public index never gets
one, because it has no key and would show the names. If every protected zone is open there is nothing to keep.

When a zone opens, the rows of the other open zones that name a tag it has (and that it did not touch after
the rename) are pending for it. A setting in the service's configuration (`tagSync`, Settings, Behavior) decides:

- `auto` (the default): the zone follows the rename by itself, in the unlock call, merging into a tag that
  already has the new name.
- `ask`: nothing changes; `GET /api/tags/pending` lists them and a dialog asks, once per rename, to join or keep
  the tags apart (`POST /api/tags/pending/resolve {zone, id, join}`). Either answer marks it handled.

A row is deleted when every protected zone has handled it. A row that cannot be matched stays harmlessly
until then. Limit: a tag that exists only in Public and in a locked zone leaves no row anywhere (Public cannot
hold one), so that zone keeps its old name; the user can rename it there.

## 4. Still open

- There is no recovery, on purpose.

## 5. Folders with a password of their own

Any folder, of Public or of a protected zone, can have its own password (GDD 5.3). One without it is protected by the
place it is in and nothing more. In the code such a folder is a **vault**, and it is a small protected zone: a directory
with a random name at the library root, with its own `zone.hdr`, encrypted index, `data` and `thumbs`, and a key of its
own that nothing else uses. The formats are those of `crypto-format.md`, with nothing added.

- **What opens it.** Its header has two slots: its password, and the master key. So "Unlock all" opens it, and its own
  prompt also takes the master password when the setting for single zones allows it. Opening the zone around it does not
  open it.
- **What is seen from outside.** The index of the zone around it keeps one row: the folder's name, its place and that it
  is locked. Not how many files it has, nor their names, sizes or tags. The name can be hidden too, and then the row has
  only a random id and the app shows "Locked folder". Names are shown unless the user asks for that. `zones.json` lists
  the ids of the vaults and which one is inside which, so how many there are can be known from the disk.
- **A folder of Public** stops being in the Explorer when it gets a password. In the app it stays where it was.
- **Vaults inside vaults** work, and each one opens on its own. Locking a zone, or a vault, locks what is inside it.
- **Per session,** like a zone. Whoever gives a folder a password goes on with it open.
- **Moving, renaming and deleting** one only touches its row, so it can be locked meanwhile. A hidden name needs it open
  to be changed. In the trash it stays encrypted, and deleting it for good deletes its directory, with its key.
- **Its trash** is its own, encrypted with it, and is listed with that of the zone around it while it is open.
- **Tags** are its own too, as in any zone (`docs/tags.md`). Moving a file out of it always makes its tags more visible, so
  the app says so and offers to undo it.
- **Rules.** What is in a vault of Public is treated as what is in Private: exporting or dragging it out says that the copy
  is decrypted, its views are not stored in Public's index, and what is on screen of it goes when it locks.

Giving a folder a password, and taking it away, are transfers (`docs/transfers.md`): all or nothing, verified, and nothing
readable is left behind.

1. *Giving it* asks for the new password and the master one, which wraps the second slot. The guardian makes the key; an
   empty vault is made with a mark, `making`, that is on the disk before anything else. Then the files move in, and the
   mark goes at the moment the transfer commits. One that still has it when the library opens is deleted: the folder is
   as it was.
2. *Taking it away* needs it open and its trash empty, because a deleted file has no place in the zone around it that the
   user chose. The files move out, and then the vault goes, with its key.

Folders change id both times. The job's `folderId` is the new one when it ends.

Endpoints, for a folder or a file: `POST /api/vaults/check {id}` tells the room it takes and what cannot come, `/protect
{id, password, master, hideName, hideTags, leaveOut}`, `/unprotect {id, leaveOut}` and `/hide {id, name, tags}`. Unlocking,
locking and changing the password are those of a zone, with `vault:<id>` as the zone. A vault in a zone the session has
not opened answers as one that does not exist.

## 6. Files with a password of their own

A file with a password is a vault that holds only that file, so all of section 5 is true of it: its own directory, header
and key, its password or the master one, one file at a time. The password of the folder it is in does not open it, but that
folder has to be open to see it. What differs:

- **What is seen while it is locked.** It is listed where it was, with a padlock in place of its thumbnail. Two switches,
  both off unless the user turns them on, hide its name ("Locked file" is shown) and its tags. What is told is kept in the
  row the zone around it has, so for a file of Public it can be read on the disk; what is hidden is only inside the vault.
  Its kind, size, date and dimensions are never told.
- **Search and filters** find it while it is locked by what it tells and nothing else. A hidden tag matches no filter, not
  even one that leaves the tag out, because the answer would tell.
- **Order.** Its real date and size are only known while it is open, so with some orders it changes place when it is opened
  or locked. In the manual order files with a password always come last: they cannot be placed by hand.
- **Its id.** The vault has the id of the file inside. A file of a protected zone keeps the one it had; one of Public gets
  a new one, both when the password is given and when it is taken away.
- **Moving and deleting** it can be done while it is locked, and the trash shows it as a file, with no more than it told.
  Selected among others, it is the one left out of an export or of a change of tags while it is locked.
- **On screen,** opening it asks for the password in the viewer. Locking it closes the viewer.

## 7. What can be seen without the password

Encryption hides what the files are, not that they are there. Somebody with the drive in hand, or another program on the
computer, can tell this from a locked library:

- **How many files** each zone has, and each folder with a password of its own. Every item is one file in `data`, and every
  thumbnail one in `thumbs`.
- **The size of each one**, to the byte: the container adds a header and a tag per block, and nothing hides the length. A
  file that is known to somebody could be guessed by its size.
- **When each one got there**: the dates of the file on the disk are those of the import or the move. The original date is
  only inside the index.
- **How many are in the trash** of each zone, their sizes and when they were deleted.
- **Which directory is Private and which is Hidden**, and which folders with a password are inside which others
  (`zones.json`). Every library has both zones, so that says nothing about whether they are used, but the number of files
  does.
- **How big the index is**, which grows with the number of files and tags.
- **Everything about Public**: its files, and in `index/public.db` its tags and titles, readable. There are also the names
  of folders with a password of their own in it, and the names and tags of such files, unless the user hides them.
- **Where the library is**: the settings of the app say it, outside the library.

What cannot be told: the names, types, contents, tags, folders and original dates of what is protected, whether two files
of the same size are the same, and whether a password that was tried is close to the right one. To hide the rest too, keep the library on a
drive that is encrypted whole, with BitLocker for example.
