# Laniakea UI (preview)

Svelte + Vite interface. For now it runs against an in-memory **mock** of the
service (`src/lib/api/mock-api.ts`), so it can be tried without the Rust side.

## Run it

Requires Node.js 20 or newer. From this `ui` folder:

```
npm install
npm run dev
```

Then open http://127.0.0.1:5173 in a browser. Stop the server with Ctrl+C.

## Checks

```
npm run check        # type check (svelte-check)
npm run check:i18n   # every key in en.json exists in es.json and vice versa
npm run build        # production build into dist/
```

## Mock test values

These passwords exist only in the mock (`src/lib/mock/fixtures.ts`):

| What | Password |
|---|---|
| Private zone | `private` |
| Hidden zone ("Show hidden folder…") | `hidden` |
| Private > Vault (folder with its own lock) | `vault` |

`Public > Stress test` holds 100,000 items to exercise the virtualized list.

## Personal test data

The committed fixtures use neutral names. To test with your own folder and
tag names, create `ui/local-test-data/fixtures.ts` (git-ignored) exporting
`ZONES` and `TAG_POOL` with the same shape as `src/lib/mock/fixtures.ts`.
When the file exists the mock uses it; restart `npm run dev` after creating it.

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
- The hidden zone is never listed until unlocked, and unlock attempts take the
  same time whether they succeed or not.
