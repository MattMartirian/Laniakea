# Themes

A theme is a set of colour variables on the root element. Switching one is a single attribute
change (`data-theme` and `data-scheme`), so the whole app repaints at once, with no restart and no
reload. The saved choice is read in `main.ts` before the first paint, so there is no flash.

## Where things live

- `ui/src/styles/tokens.css`: the variables, with the `dark` default and the `light` theme.
- `ui/src/styles/themes.css`: every other theme, one `:root[data-theme='id']` block each.
- `ui/src/lib/themes.ts`: the list of themes (id, dark or light scheme, swatch colours for Settings).
- Components use only the variables (`var(--text)`, `var(--surface-2)`, `var(--accent)`, the
  `--kind-*` file colours). No component should carry a literal colour for its own surfaces or text.
  A few things are deliberately fixed: image and video overlays, shadows and scrims.

## Add a theme

1. Add a block to `themes.css` that sets every variable listed in the existing blocks
   (`--bg`, `--surface-1..3`, `--border`, `--text`, `--text-2`, `--text-3`, `--accent`,
   `--accent-strong`, `--accent-text`, `--danger`, `--warning`, `--success`, `--focus`) and
   `color-scheme`. Light themes also inherit the `--kind-*` text colours from
   `:root[data-scheme='light']`; override them only if the theme needs it.
2. Add an entry to `THEMES` in `themes.ts` with its scheme and the three swatch colours (background,
   surface, accent), equal to the CSS.
3. Add `settings.theme.<id>` to `en.json` and `es.json`.
4. Run `npm run check:themes` in `ui/`. It reads the CSS and fails when a pair is below WCAG AA.

## Contrast rules the check enforces

| Pair | Minimum |
| --- | --- |
| `text`, `text-2` on the page and the three surfaces | 4.5 : 1 |
| `text-3` on `surface-1` and `surface-2` | 4.5 : 1 (4.0 on `surface-3`, where it only holds hints) |
| `accent-text` on `accent` and `accent-strong` | 4.5 : 1 |
| `accent`, `danger`, `warning`, `success` on `surface-1` and `surface-2` | 4.5 : 1 |
| `focus` on the page | 3 : 1 |
| `border` on the page | 1.2 : 1 (visible, not loud) |

Design language for the extra themes: low saturation, pastel accents, calm surfaces one small step
apart, and text that stays clearly readable.
