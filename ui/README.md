# Laniakea UI

Svelte + Vite interface. In the desktop app it is served by the Laniakea
service and talks to it over HTTP (`src/lib/api/http-api.ts`). `npm run dev`
runs it in a browser against an in-memory **mock** of the service
(`src/lib/api/mock-api.ts`), so the design can be tried without the Rust side.
To run the real app, see the main README.

## Run it

Requires Node.js 22 or newer. From this `ui` folder:

```
npm install
npm run dev
```

Then open http://127.0.0.1:5173 in a browser. Stop the server with Ctrl+C.

## Checks

```
npm run check        # type check (svelte-check)
npm run check:i18n   # every key in en.json exists in es.json and vice versa
npm run check:motion # every animation goes through src/lib/motion
npm run check:themes # contrast and metadata of every theme
npm test             # unit tests
npm run build        # production build into dist/ (served by the service)
```

`npm run desktop` runs the real desktop app with hot reload instead: Vite in
"desktop" mode passes `/api` calls to the service (see the root README).

## Mock test values

These passwords exist only in the mock (`src/lib/mock/fixtures.ts` and `mock-api.ts`). The real app has none: you
choose yours in the first-run wizard.

| What | Password |
|---|---|
| Master password | `master` |
| Private zone | `private` |
| Hidden zone | `hidden` |
| Private > Vault (a folder with its own lock, in the mock only) | `vault` |

`Public > Stress test` holds 100,000 items to exercise the virtualized list.

## Personal test data

The committed fixtures use neutral names. To test with your own folder and
tag names, create `ui/local-test-data/fixtures.ts` (git-ignored) exporting
`ZONES` and `TAG_POOL` with the same shape as `src/lib/mock/fixtures.ts`.
When the file exists the mock uses it; restart `npm run dev` after creating it.

## Where things are

| Folder | What it holds |
| --- | --- |
| `src/components` | The screens and their pieces; `views/` has the list views and `wizard/` the first run |
| `src/lib/api` | The one interface to the service, with its two versions: HTTP and mock |
| `src/lib/state` | Shared state |
| `src/lib/motion` | Every animation, and the setting that reduces or stops them |
| `src/lib/i18n` | The texts, in English and Spanish |
| `src/lib/devtools` | Diagnostics for development, left out of a build made with `LANIAKEA_DEVTOOLS=off` |
| `src/themes` | The themes (see `docs/themes.md`) |

## Keyboard

| Keys | Action |
|---|---|
| `/` | Focus the search box |
| `Ctrl+Shift+L` | Lock everything (panic shortcut) |
| Arrows, `Home`, `End` | Move in the folder tree or the item list |
| `Space`, `Shift+Arrows`, `Ctrl+A` | Select items |
| `Enter` | Open folder or item |
| `Shift+F10` | Actions menu for the current item |
| `Esc` | Clear selection, close menus and dialogs |

## Rules followed here (see the GDD)

- Every UI string lives in `src/lib/i18n/*.json` (English first, Spanish ready).
- Every animation goes through `src/lib/motion` (levels: system, full, reduced, none).
- Lists are virtualized; items load page by page.
- The Hidden zone can be taken off the folder list (Settings), and a failed unlock says the same whatever
  the reason.
