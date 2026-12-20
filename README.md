# Laniakea

Laniakea is a private, encrypted personal library for your files, links and notes. You organize everything with folders and booru-style tags, so finding something can be as quick as combining a few tags, and the app is meant to feel like something you open every day rather than an archive you visit once a year. It runs on your own machine, with no third-party account and no cloud sync, and its protected zones are encrypted so that nothing in them is readable on disk without your password.

## Status

Laniakea is in early development. It has not been audited, its storage format may still change, and it is **not ready for use**. Please don't trust it with data you can't afford to lose.

## How it's built

Laniakea is heavily vibe-coded: most of the code is written with AI assistance. That doesn't mean it's taken on faith. Every change goes through manual code review, the security-critical parts (encryption, key handling, sessions) get the most skeptical review of all, and security and performance are revisited and tested continuously rather than checked once.

## Zones

Everything in the library lives in one of three zones:

- **Public** holds ordinary, unencrypted files.
- **Private** is fully encrypted and shown with a lock.
- **Hidden** is encrypted the same way, and the app never reveals whether it exists.

## Stack

- **Core:** Rust, with an Axum service layer
- **Storage:** SQLite for the Public zone, and a separate SQLCipher database for each encrypted zone
- **Interface:** Svelte
- **Desktop shell:** Tauri

## License

Laniakea is **source-available**, not open source. It is released under the [PolyForm Noncommercial License 1.0.0](https://polyformproject.org/licenses/noncommercial/1.0.0); the full text is in [LICENSE](LICENSE).

In short, you are free to use, study, modify and fork it for any noncommercial purpose. You may not sell the code, or any modified version of it, or use it for commercial purposes. If you share a copy or a fork, include the license and its required notice with it.

Copyright (c) 2026 Matías Ezequiel Martirian.
