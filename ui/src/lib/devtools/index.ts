/**
 * Devtools: diagnostics for developing Laniakea, never for users. Every devtool
 * lives in this folder, is documented here, and is guarded by this one flag.
 *
 * `DEVTOOLS` is a build-time constant (see vite.config.ts). It is true unless the
 * build runs with `LANIAKEA_DEVTOOLS=off`, which a release build must do:
 *
 *     $env:LANIAKEA_DEVTOOLS = 'off'; npm run build
 *
 * With it off, every `if (DEVTOOLS)` branch is removed from the bundle: no shortcut
 * is registered, no overlay exists and no stored preference is read.
 *
 * To add a devtool: put it in this folder, read `DEVTOOLS` before doing anything
 * (including at module level), and call it from the app only as `DEVTOOLS && …`.
 *
 * Current devtools:
 * - drag-debug: Ctrl + Alt + D shows how a drag's drop place is calculated.
 * - wizard-preview: Ctrl + Alt + W opens the first-run wizard (visual only) to judge its look.
 * - start-preview: Ctrl + Alt + A shows the start screen, animation included, until the same keys take it away.
 * - demo-galaxy: the sparkle button in the view bar shows a galaxy of invented items.
 */
export const DEVTOOLS: boolean = __DEVTOOLS__;
