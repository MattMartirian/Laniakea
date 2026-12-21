# Laniakea UI (preview)

Svelte + Vite interface. In the desktop app it is served by the Laniakea
service and talks to it over HTTP (`src/lib/api/http-api.ts`). `npm run dev`
runs it in a browser against an in-memory **mock** of the service
(`src/lib/api/mock-api.ts`), so the design can be tried without the Rust side.
To run the real app, see the main README.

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
npm run build        # production build into dist/ (served by the service)
```

`npm run desktop` runs the real desktop app with hot reload instead: Vite in
"desktop" mode passes `/api` calls to the service (see the root README).

## Mock test values

These passwords exist in the mock (`src/lib/mock/fixtures.ts`). Until encryption
arrives in 0.2, the real service also opens Private and Hidden with them, always
empty (`crates/laniakea-service/src/prototype_zones.rs`); folder passwords
and the master password work in the mock only:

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

## Layouts (prototype)

The **Test** tab on the right edge switches the whole screen layout live, to
compare ideas with the same data. The choice is remembered in this browser.
Each layout lives in its own folder under `src/layouts/` and shares the
components and state in `src/components/` and `src/lib/`.

| Layout | Idea |
| --- | --- |
| Current (`classic`) | Tree, header with path, filters, items. |
| Shelf (`shelf`) | Dense and calm: compact tree, one top bar, slim title row. |
| Command (`command`) | No sidebar: Ctrl+K palette for folders, tags and actions; jump list; status bar. |
| Inspector (`inspector`) | Three panes: tree, items, and a details panel that follows the cursor. |
| Tags first (`tags`) | Tag facets (include, exclude, off) and saved searches; folder is a scope. |
| Wall (`wall`) | Full-bleed image wall, folder tabs, bottom dock and sheets; phone-ready. |

Inspector and Wall open items in a full-screen viewer (arrow keys step, Escape closes).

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
