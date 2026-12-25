/**
 * The colour themes. Each theme is two files in `src/themes/`: `<id>.css`, a block of CSS variables
 * on the root element, and `<id>.ts`, its metadata (scheme, swatch, name and description in English
 * and Spanish). The base dark theme's variables are the `:root` defaults in `styles/tokens.css`.
 * A switch is one attribute change, so the whole app repaints at once.
 *
 * To add a theme: see docs/themes.md.
 */
import type { Locale } from './i18n/index.svelte';
import { userThemes } from './state/user-themes.svelte';

export type Scheme = 'dark' | 'light';
export type Theme = string;

export interface ThemeInfo {
  id: Theme;
  scheme: Scheme;
  /** Background, surface and accent, for the swatch in Settings. */
  swatch: [string, string, string];
  name: Record<Locale, string>;
  description: Record<Locale, string>;
}

// Every theme's CSS and metadata, found by file name, so a new theme needs no edit here.
import.meta.glob('../themes/*.css', { eager: true });
const found = import.meta.glob<{ default: ThemeInfo }>('../themes/*.ts', { eager: true });

/** The order they appear in Settings. A theme not listed goes last, by name. */
const ORDER = [
  'dark', 'light',
  'dusk', 'forest', 'ocean', 'sand', 'mint', 'lavender', 'rose',
  'rip', 'unit', 'campfire', 'signal', 'rain', 'lab', 'vader', 'chamber', 'grid', 'neon', 'boca',
  'underworld', 'foundry', 'engine', 'spacejazz', 'idol', 'mist', 'jumpsuit', 'freighter',
  'beskar', 'plastic', 'meteora', 'hood', 'reactor', 'stage', 'wings', 'realm',
  'escarcha', 'atlas', 'sakura', 'citrus', 'graphite', 'mono', 'terminal', 'prestige',
];
const rank = (id: string): number => (ORDER.includes(id) ? ORDER.indexOf(id) : ORDER.length);

export const THEMES: ThemeInfo[] = Object.values(found)
  .map((m) => m.default)
  .sort((a, b) => rank(a.id) - rank(b.id) || a.id.localeCompare(b.id));

/** The themes of the app, then the ones the user built (see user-themes.svelte.ts), in the order they were made. */
export function allThemes(): ThemeInfo[] {
  return [
    ...THEMES,
    ...userThemes.list.map(
      (x): ThemeInfo => ({
        id: x.id,
        scheme: x.scheme,
        swatch: [x.colors.bg, x.colors['surface-2'], x.colors.accent],
        name: { en: x.name, es: x.name },
        description: { en: 'Your own theme', es: 'Tu propio tema' },
      }),
    ),
  ];
}

export const DEFAULT_THEME: Theme = 'dark';

export function isTheme(value: unknown): value is Theme {
  return THEMES.some((t) => t.id === value) || (typeof value === 'string' && userThemes.find(value) !== undefined);
}

export function schemeOf(theme: Theme): Scheme {
  return THEMES.find((t) => t.id === theme)?.scheme ?? userThemes.find(theme)?.scheme ?? 'dark';
}

/** Puts a theme on the page. It is the only place that touches the attributes. */
export function applyTheme(theme: Theme): void {
  const root = document.documentElement;
  root.dataset.theme = theme;
  root.dataset.scheme = schemeOf(theme);
}
