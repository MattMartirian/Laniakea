/** Prototype switches. Each one documents which GDD rule it bends. */

/**
 * Default of the "Show the Hidden zone in the folder list" setting. With it
 * on, Hidden is listed locked next to Private, which deliberately relaxes
 * INV-S6 (the app must never reveal that the Hidden zone exists). The product
 * default is false; it is true while the owner tries the design out
 * (decided 2026-12-21). Users can turn it off in Settings either way.
 */
export const SHOW_HIDDEN_ZONE_DEFAULT = true;
