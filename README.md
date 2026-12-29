# Laniakea

A private library for your files, on your own computer. Images, GIFs, videos, music and any other file, organized with folders and booru-style tags, with encrypted zones for what nobody else should see.

> [!WARNING]
> **Version 0.2.0 is a preview: early development, not audited.** Don't trust it with the only copy of anything you can't afford to lose.

## The idea

A folder of files is easy to fill and hard to enjoy. Laniakea gives those files a place that is quick to search, pleasant to look at and meant to be opened every day, without handing them to anyone. There is no account, no cloud, no sync and no telemetry. The library is a folder you choose, on a drive you own.

Three priorities decide every change, in this order: **security, then speed, then vitality** (an interface that feels alive but never makes you wait).

### Three zones

| Zone | On disk | In the app |
| --- | --- | --- |
| **Public** | Ordinary files in ordinary folders, which you can also open from the Explorer | Always open |
| **Private** | Encrypted: contents, names, folders, tags and thumbnails | Listed with a padlock until you unlock it |
| **Hidden** | Encrypted in the same way | The same, and you can take it off the folder list |

Every library has all three, so finding a Hidden zone says nothing about whether it is used.

## What it does today

**Organize**

- Import files or whole folders, by copying or moving them, all or nothing: if it is cut halfway it is undone, and an original is only deleted once every copy has been verified.
- Tags with colours, suggestions, typo detection and bulk editing. Filter by tags to include, tags to exclude or "any of these".
- Search by name, filter by type of file, and sort by date, title, size, at random or by hand.
- Five views (masonry, cards, list, headlines and a galaxy), remembered per folder, that stay fluid in folders with a hundred thousand files.
- Move files between zones. They are encrypted or decrypted on the way, and nothing readable is left behind in Public's index or thumbnails.
- A trash per zone, kept for 30 days.

**View**

- Images: zoom, pan, rotation, pixel art mode, side-by-side comparison, histogram and camera data.
- Videos: frame-by-frame steps, speed, playing backwards, repeating a section, named marks, resuming where you left off, and any frame as the thumbnail. Animated GIFs get most of the same controls.
- Music: tags, cover, waveform, spectrogram, live spectrum and an equalizer.
- Any other kind of file can be kept and organized, but not viewed.
- Open where a Public file or folder is in the File Explorer, from its right-click menu.

**Protect**

- One master password, and optionally separate ones for Private and Hidden.
- Give any folder or single file a password of its own, in Public too. It is encrypted and leaves the File Explorer, and its name (and a file's tags) can be hidden as well.
- Lock everything with a shortcut (`Ctrl + Shift + L`) or after a time without activity.
- Save copies of files to any folder outside the library. Copies taken out of Private or Hidden are decrypted, and the app says so.
- Back up everything, or only some zones or the settings, into one encrypted file. Restore it into an empty folder, add it to your current library or replace the library with it.

**Make it yours**

- More than 40 themes and a builder for your own, configurable viewer shortcuts and right-click menus, and animations you can reduce or turn off.
- English and Spanish.

The formats it can show, and why some are missing, are in [docs/formats.md](docs/formats.md).

### Not there yet

- It is developed and tested for Windows. The core also builds on Linux, but the app is not supported there or on macOS.

## Security

- **Encryption.** Files are sealed with XChaCha20-Poly1305, each with its own random key. The index of each protected zone is a separate SQLCipher database. Passwords go through Argon2id (256 MiB) and are never stored. All of it comes from known libraries; there is no homemade cryptography.
- **Separate processes.** The *guardian* is the only process that holds the keys of your files. The *worker* makes the thumbnails and reads music without ever seeing a key, so a malicious file that breaks it finds none. The service in between listens on this computer only.
- **Nothing readable left behind.** Starting the app unlocks nothing, protected zones lock when the computer sleeps or its screen locks, and locking a zone wipes its keys and drops its names and thumbnails from the app. Tests look for traces of protected data on disk.

> [!IMPORTANT]
> **There is no recovery.** If you forget the master password, nobody can open your protected zones again, not even with the source code.

It does not protect you from malware running while a zone is unlocked, from someone looking at your screen, or from old blocks an SSD may keep after a file is deleted. While a zone is unlocked, the service also holds the key of that zone's index (names and tags, not contents).

What a locked library still tells, like how many files there are and their sizes, is in [docs/protected-zones.md](docs/protected-zones.md#7-what-can-be-seen-without-the-password). To report a problem, see [SECURITY.md](SECURITY.md).

The details are in [docs/crypto-format.md](docs/crypto-format.md), [docs/protected-zones.md](docs/protected-zones.md), [docs/process-isolation.md](docs/process-isolation.md), [docs/backup.md](docs/backup.md) and [docs/transfers.md](docs/transfers.md).

## Get it

The [releases](https://github.com/MattMartirian/Laniakea/releases) have two versions for Windows. Neither is signed yet, so Windows warns about an unknown publisher; `SHA256SUMS.txt` has the hash of each file.

- **Installer.** Installs the app for you or for everyone, and keeps its settings in `%LOCALAPPDATA%\Laniakea`.
- **Portable.** Extract the whole zip and run `laniakea.exe`. It makes a `mydata` folder next to it and keeps everything there, so it can live on a USB drive.

Version 0.1.0 cannot open a library once 0.2 has opened it. Make a backup first.

## Build it on Windows

You need:

- [Rust](https://rustup.rs) (stable) and the Visual Studio C++ build tools
- [Node.js](https://nodejs.org) 22 or newer
- [Strawberry Perl](https://strawberryperl.com), to build SQLCipher. It must come before Git's perl on `PATH`, so use PowerShell and not Git Bash. [NASM](https://nasm.us) is recommended too.
- WebView2, which Windows 11 already has

In PowerShell:

```powershell
git clone https://github.com/MattMartirian/Laniakea.git
cd Laniakea\ui
npm install
$env:LANIAKEA_DEVTOOLS = 'off'
npm run build
cd ..
cargo build --release
.\target\release\laniakea.exe
```

The first build takes several minutes. Build the whole workspace, as above: the app needs `laniakea-worker.exe` and `laniakea-guardian.exe` next to `laniakea.exe`. Without them there are no thumbnails and no protected zones.

On the first run a wizard asks where to keep the library and for your master password. The app's own settings are in `%LOCALAPPDATA%\Laniakea`.

## Develop

```powershell
cd ui
npm install
npm run desktop
```

This builds the worker and the guardian and opens the app in debug. Changes in `ui/` show at once, and changes in the Rust code rebuild and restart the app. It needs port 47820 free, so close any other Laniakea first. To try things without touching your own library, set `$env:LANIAKEA_HOME` to an empty folder first (debug builds only).

| Part | What it is |
| --- | --- |
| `crates/laniakea-core` | The library on disk: folders, indexes, import, tags, trash, backups |
| `crates/laniakea-crypto` | Encrypted formats and key handling |
| `crates/laniakea-guardian` | The process that holds the keys |
| `crates/laniakea-worker` | The process that decodes untrusted files |
| `crates/laniakea-service` | The local HTTP API (Axum) that ties them together and serves the interface |
| `crates/laniakea-desktop` | The window (Tauri and WebView2) |
| `ui` | The interface (Svelte), see [ui/README.md](ui/README.md) |

Conventions and checks are in [CONTRIBUTING.md](CONTRIBUTING.md), and how a release is made in [docs/release.md](docs/release.md).

### Written with AI

Most of the code is written with AI assistance, and that is worth knowing before you trust it. Changes are kept small so they can be reviewed, the security-critical parts get the most scrutiny, and tests run on every change. None of that replaces an external audit, which has not happened.

## Where it is going

What changed in each version is in [CHANGELOG.md](CHANGELOG.md).

Planned next, with no dates: saving links and notes, and use from a phone on your own network.

## License

Laniakea is **source-available**, not open source. It is released under the [PolyForm Noncommercial License 1.0.0](https://polyformproject.org/licenses/noncommercial/1.0.0); the full text is in [LICENSE](LICENSE).

In short, you are free to use, study, modify and fork it for any noncommercial purpose. You may not sell the code, or any modified version of it, or use it for commercial purposes. If you share a copy or a fork, include the license and its required notice with it.

Copyright (c) 2026 Matías Ezequiel Martirian.
