# Themes

A theme is a set of colour variables on the root element. Switching one is a single attribute
change (`data-theme` and `data-scheme`), so the whole app repaints at once, with no restart and no
reload. The saved choice is read in `main.ts` before the first paint, so there is no flash.

## Where things live

Each theme is two files in `ui/src/themes/`, found by name, so nothing else needs editing:

- `<id>.css`: a `:root[data-theme='<id>']` block with the colour variables.
- `<id>.ts`: its metadata: `id`, `scheme` (`dark` or `light`), `swatch` (background, surface, accent,
  for the card in Settings), and a `name` and a short `description` in English and Spanish.

The base theme, Laniakea (`dark`), is the `:root` default in `ui/src/styles/tokens.css`; its metadata
is `themes/dark.ts`. `ui/src/lib/themes.ts` collects the files and holds only the display order.

Components use only the variables (`var(--text)`, `var(--surface-2)`, `var(--accent)`, the `--kind-*`
file colours). No component should carry a literal colour for its own surfaces or text. A few things
are deliberately fixed: image and video overlays, shadows and scrims.

## In Settings

The Themes page has a filter (All, Light, Dark) and a star on every card. Starred themes go to the
top in the order they were starred; the choice is kept in `localStorage` (`laniakea.favoriteThemes`).
A theme that is removed later simply drops out of the saved list.

## Add a theme

1. Copy a theme of the same scheme in `ui/src/themes/` to `<id>.css` and `<id>.ts`, and change the
   colours. Set every variable (`--bg`, `--surface-1..3`, `--border`, `--text`, `--text-2`,
   `--text-3`, `--accent`, `--accent-strong`, `--accent-text`, `--danger`, `--warning`, `--success`,
   `--focus`) and `color-scheme`. Light themes inherit the `--kind-*` text colours from
   `:root[data-scheme='light']`.
2. In `<id>.ts`, set the id, the scheme, the swatch (equal to the CSS), and the name and description
   in both languages. A short line that nods to the idea of the theme works well.
3. Optionally add the id to `ORDER` in `lib/themes.ts` to place it; otherwise it goes last.
4. Run `npm run check:themes` in `ui/`. It fails on a contrast below WCAG AA, on a swatch or scheme that
   disagrees with the CSS, and on a missing name or description.

## Contrast rules the check enforces

| Pair | Minimum |
| --- | --- |
| `text`, `text-2` on the page and the three surfaces | 4.5 : 1 |
| `text-3` on `surface-1` and `surface-2` | 4.5 : 1 (4.0 on `surface-3`, where it only holds hints) |
| `accent-text` on `accent` and `accent-strong` | 4.5 : 1 |
| `accent`, `danger`, `warning`, `success` on `surface-1` and `surface-2` | 4.5 : 1 |
| `focus` on the page | 3 : 1 |
| `border` on the page | 1.2 : 1 (visible, not loud) |

Design language: calm surfaces one small step apart, one accent, readable text. The pastel set is
low in saturation; the pop-culture set may be bolder.

## The fade between themes

Choosing a theme fades the colours over 0.7 s (`ui/src/lib/theme-fade.ts`). Every colour variable is blended in
OKLCH (`color-lerp.ts`): the hue takes the short way round the wheel and chroma and lightness move in a line, so the
colours in between stay clean instead of passing through grey as they would in RGB. A grey end has no hue, so it
borrows the other end's; a colour that falls outside sRGB loses chroma until it fits.

A `requestAnimationFrame` loop writes only the variables that differ, as inline custom properties. Switching again
mid-fade starts from the colours on screen at that moment and restarts the 0.7 s clock, so two similar themes just
fade slowly. When the fade ends the inline values are removed, so the final colours are the theme's own tokens, and
the contrast check still holds. With animations reduced or off, the switch is instant. The fade needs `#rrggbb`
values; a variable written any other way switches at once.
