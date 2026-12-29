# Contributing

Laniakea puts security first, speed second and vitality third. Keep that order when a change has to choose.

## Code conventions

- **All new Rust code is formatted with rustfmt.** The settings are in `rustfmt.toml`. Run `cargo fmt --all` before committing; CI runs `cargo fmt --all -- --check` and fails on any difference.
- **Clippy must be clean.** `cargo clippy --workspace --exclude laniakea-desktop --all-targets -- -D warnings`.
- **Dependencies are checked.** `cargo deny check` (licenses, sources) and `cargo audit` (known vulnerabilities) run in CI. Rules are in `deny.toml`.
- **Tests come with the change.** Anything that touches protected zones, keys or what lands on disk keeps the canary test (`crates/laniakea-service/tests/canary.rs`) passing.
- **UI text goes through i18n.** `ui/src/lib/i18n/en.json` and `es.json` keep the same keys (`npm run check:i18n`).
- **Animations go through the `motion` module**, never straight CSS durations.
- **English everywhere in the repository:** code, comments, commits and docs.

## Commits

- Small and atomic: little code per commit, so each change is easy to read and audit.
- A formatting-only change is its own commit and changes nothing else.

## Never commit secrets

No passwords, keys, recovery material, zone headers or indexes, even as a test fixture. Tests create throwaway data in temporary folders. The only exception is `docs/crypto-format-examples.json`, the published examples of the format, whose keys are bytes that count up.
