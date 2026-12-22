/**
 * The colour themes. The colours themselves live in CSS (`styles/tokens.css` for dark and light,
 * `styles/themes.css` for the rest), as variables on the root element, so a switch is one attribute
 * change and repaints at once. This list says which themes exist, whether each is a dark or a light
 * scheme, and the three colours its swatch shows in Settings.
 *
 * To add a theme: see docs/themes.md.
 */

export type Scheme = 'dark' | 'light';

export interface ThemeInfo {
  id: string;
  scheme: Scheme;
  /** Background, surface and accent, only for the swatch in Settings. Keep them equal to the CSS. */
  swatch: [string, string, string];
}

export const THEMES = [
  { id: 'dark', scheme: 'dark', swatch: ['#111318', '#1e222b', '#8f9dff'] },
  { id: 'light', scheme: 'light', swatch: ['#f5f6f9', '#eef0f5', '#4152d9'] },
  { id: 'dusk', scheme: 'dark', swatch: ['#1b1a22', '#2a2735', '#b9a7f0'] },
  { id: 'forest', scheme: 'dark', swatch: ['#171c1a', '#252d29', '#9fd3b4'] },
  { id: 'ocean', scheme: 'dark', swatch: ['#151b22', '#222c37', '#94c4ee'] },
  { id: 'sand', scheme: 'light', swatch: ['#f6f1e9', '#efe8dc', '#8f5233'] },
  { id: 'mint', scheme: 'light', swatch: ['#eef5f1', '#e3eee8', '#2a6f53'] },
  { id: 'lavender', scheme: 'light', swatch: ['#f3f1f8', '#e9e6f2', '#5d4fb3'] },
  { id: 'rose', scheme: 'light', swatch: ['#f8f1f2', '#f0e4e6', '#a0405b'] },
  { id: 'rip', scheme: 'dark', swatch: ['#130d0b', '#261917', '#ff7a3d'] },
  { id: 'unit', scheme: 'dark', swatch: ['#130d1d', '#231736', '#9dff6a'] },
  { id: 'campfire', scheme: 'dark', swatch: ['#0f1522', '#1d2740', '#ffb454'] },
  { id: 'signal', scheme: 'dark', swatch: ['#10151a', '#1e272f', '#e8665f'] },
  { id: 'rain', scheme: 'dark', swatch: ['#050a06', '#101b12', '#3dff6e'] },
  { id: 'lab', scheme: 'dark', swatch: ['#12191a', '#202c2d', '#f4d03f'] },
  { id: 'vader', scheme: 'dark', swatch: ['#0a0a0c', '#19191d', '#ff4a3d'] },
  { id: 'chamber', scheme: 'light', swatch: ['#e9edf0', '#dde3e8', '#a84007'] },
  { id: 'grid', scheme: 'dark', swatch: ['#04090f', '#0e1c29', '#4de6ff'] },
  { id: 'neon', scheme: 'dark', swatch: ['#170f2b', '#2a1c4a', '#ff7ad1'] },
] as const satisfies readonly ThemeInfo[];

export type Theme = (typeof THEMES)[number]['id'];

export const DEFAULT_THEME: Theme = 'dark';

export function isTheme(value: unknown): value is Theme {
  return THEMES.some((t) => t.id === value);
}

export function schemeOf(theme: Theme): Scheme {
  return THEMES.find((t) => t.id === theme)?.scheme ?? 'dark';
}

/** Puts a theme on the page. It is the only place that touches the attributes. */
export function applyTheme(theme: Theme): void {
  const root = document.documentElement;
  root.dataset.theme = theme;
  root.dataset.scheme = schemeOf(theme);
}
