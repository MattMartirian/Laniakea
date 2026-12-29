# Changelog

## 0.2.0 (preview, 2026-12-29)

A library or a backup of 0.1.0 opens as it is. Nothing has to be encrypted again. Once 0.2 has opened a library, 0.1.0
refuses to open it.

**Added**

- Videos, music and files of any size in Private and Hidden. They are encrypted by blocks, so playing or seeking opens
  only the part that is needed.
- A password of its own for any folder or single file. The master password opens it too.
- Moving whole folders between zones, with their structure and their tags.
- Importing and moving as one transaction: everything arrives or nothing changes, also if the power goes out. Tasks show
  their progress and can be paused, resumed and cancelled, and say beforehand if the disk has no room.
- Saving copies of files outside the library, with a warning when the copy is decrypted.
- Locking the zones when the computer sleeps, when its screen locks and when the session ends. The first two can be turned off.
- Covering what is on screen while another window is in use and something protected is open. It can be turned off.
- "Show in File Explorer" for what is in Public.
- Finding a library that moved, or one from another computer, from the first screen.
- An installer for Windows, and a portable version that keeps everything in a `mydata` folder next to the program.

**Security**

- The keys, and what the process that holds them decrypts, are kept out of the
  paging file, and neither it, the service nor the media worker leaves a crash dump.
- The time without use is now counted by the service, so a window that hangs does not leave a zone open.
- If the process that holds the keys ends by itself, the zones lock.
- The search index of Windows leaves the encrypted folders out.
- Copies that a cut left behind in 0.1.0 are cleared.

**Format**

- The encrypted format is frozen as version 1. There are published examples for other programs to check against.

## 0.1.0

The base library: Public, Private and Hidden zones, folders, tags, search, five views, viewers for images, video and
music, a trash, and encrypted backups.
