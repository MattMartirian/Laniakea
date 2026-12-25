/**
 * The user's own theme ("Build your own theme"): every colour variable the app uses, its defaults, and the CSS the
 * theme becomes. Nothing here touches the page. Whatever is stored or typed passes `sanitize`, so only a known
 * variable name and a `#rrggbb` colour can ever reach the style sheet.
 */
import type { THEME_VARS } from './theme-vars';
import type { Scheme } from './themes';

type VarName = (typeof THEME_VARS)[number];
export type CustomColors = Record<VarName, string>;

/** Where the variables are grouped on the builder screen. */
export const CUSTOM_GROUPS: { id: string; vars: readonly VarName[] }[] = [
  { id: 'surfaces', vars: ['bg', 'surface-1', 'surface-2', 'surface-3', 'border'] },
  { id: 'text', vars: ['text', 'text-2', 'text-3'] },
  { id: 'accent', vars: ['accent', 'accent-strong', 'accent-text', 'focus'] },
  { id: 'status', vars: ['danger', 'warning', 'success'] },
  {
    id: 'kinds',
    vars: [
      'kind-image', 'kind-image-text', 'kind-video', 'kind-video-text', 'kind-audio', 'kind-audio-text',
      'kind-link', 'kind-link-text', 'kind-note', 'kind-note-text',
    ],
  },
  { id: 'shelf', vars: ['amber', 'amber-strong', 'amber-text', 'amber-focus', 'pole'] },
];

/** The base dark theme's colours (styles/tokens.css). */
const DARK: CustomColors = {
  bg: '#111318', 'surface-1': '#171a21', 'surface-2': '#1e222b', 'surface-3': '#262b36', border: '#2e3442',
  text: '#e8eaf0', 'text-2': '#a9afbd', 'text-3': '#8a91a1',
  accent: '#8f9dff', 'accent-strong': '#6f7ff5', 'accent-text': '#0d1030',
  danger: '#ff8a8a', warning: '#f2c46d', success: '#7ad59a', focus: '#b8c1ff',
  'kind-image': '#7c8cff', 'kind-image-text': '#aeb8ff', 'kind-video': '#ff7c9c', 'kind-video-text': '#ffadc1',
  'kind-audio': '#4fd1b5', 'kind-audio-text': '#8fe6d3', 'kind-link': '#f2c46d', 'kind-link-text': '#f5d590',
  'kind-note': '#b98cff', 'kind-note-text': '#d2b6ff',
  amber: '#e3a95c', 'amber-strong': '#d49444', 'amber-text': '#1d1408', 'amber-focus': '#f0c98f', pole: '#000000',
};

/** The base light theme's colours (themes/light.css, with the light file-kind colours of tokens.css). */
const LIGHT: CustomColors = {
  ...DARK,
  bg: '#f5f6f9', 'surface-1': '#ffffff', 'surface-2': '#eef0f5', 'surface-3': '#e3e6ee', border: '#d3d7e1',
  text: '#171a21', 'text-2': '#4a5163', 'text-3': '#5f6678',
  accent: '#4152d9', 'accent-strong': '#3343c4', 'accent-text': '#ffffff',
  danger: '#c42b2b', warning: '#8a5a00', success: '#1f7a43', focus: '#3343c4',
  'kind-image-text': '#3b49a8', 'kind-video-text': '#a8344f', 'kind-audio-text': '#17705c',
  'kind-link-text': '#7d5200', 'kind-note-text': '#6638b8',
  amber: '#b66d12', 'amber-strong': '#9c5c0c', 'amber-text': '#ffffff', 'amber-focus': '#b66d12', pole: '#ffffff',
};

/** A fresh copy of a base theme's colours, the start of a new custom theme. */
export function baseColors(scheme: Scheme): CustomColors {
  return { ...(scheme === 'light' ? LIGHT : DARK) };
}

const HEX = /^#[0-9a-f]{6}$/i;

export function isHexColor(value: unknown): value is string {
  return typeof value === 'string' && HEX.test(value);
}

export function isScheme(value: unknown): value is Scheme {
  return value === 'dark' || value === 'light';
}

/** Any stored or received value as a complete, valid set of colours: what is not a known `#rrggbb` falls back to the base. */
export function sanitize(raw: unknown, scheme: Scheme): CustomColors {
  const colors = baseColors(scheme);
  if (typeof raw !== 'object' || raw === null) return colors;
  for (const name of Object.keys(colors) as VarName[]) {
    const value = (raw as Record<string, unknown>)[name];
    if (isHexColor(value)) colors[name] = value.toLowerCase();
  }
  return colors;
}

/** The id of a theme the user made, or of the draft the builder shows on the whole app while it is edited. */
export function isUserThemeId(value: unknown): value is string {
  return typeof value === 'string' && /^(my-[a-z0-9]{3,16}|draft)$/.test(value);
}

/** A theme's name as stored: no control characters or angle brackets, trimmed and at most 40 characters. */
export function cleanName(value: unknown): string {
  return typeof value === 'string' ? value.replace(/[\u0000-\u001f<>]/g, '').trim().slice(0, 40) : '';
}

/** The theme as a style rule for `id`. Only a valid id and sanitized colours go in, so nothing else can reach the style sheet. */
export function customCss(colors: CustomColors, scheme: Scheme, id: string): string {
  if (!isUserThemeId(id)) return '';
  const lines = (Object.keys(colors) as VarName[]).map((name) => `  --${name}: ${colors[name]};`);
  return `:root:root[data-theme='${id}'] {\n  color-scheme: ${scheme};\n${lines.join('\n')}\n}\n`;
}

/** WCAG 2.1 contrast ratio between two `#rrggbb` colours. */
export function contrast(a: string, b: string): number {
  const lum = (hex: string): number => {
    const c = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
    const f = (v: number) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
    return 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]);
  };
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** The colours as an inline `style` value, for a preview that wears them without touching the rest of the page. */
export function inlineStyle(colors: CustomColors, scheme: Scheme): string {
  const parts = (Object.keys(colors) as VarName[]).map((name) => `--${name}: ${colors[name]}`);
  return `color-scheme: ${scheme}; ${parts.join('; ')}`;
}
