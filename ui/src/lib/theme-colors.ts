/**
 * The colours of any theme, read off the page, to start a new theme from. The theme is put on the root element for the
 * length of the read and taken off again before the browser paints, so nothing flickers and the theme itself is never
 * touched. A theme the user built is read from its saved colours instead.
 */
import { type CustomColors, sanitize } from './custom-theme';
import { THEME_VARS } from './theme-vars';
import { type Theme, schemeOf } from './themes';
import { userThemes } from './state/user-themes.svelte';

export function colorsOfTheme(theme: Theme): CustomColors {
  const mine = userThemes.find(theme);
  if (mine) return { ...mine.colors };
  const root = document.documentElement;
  const was = { theme: root.dataset.theme, scheme: root.dataset.scheme, style: root.getAttribute('style') };
  const scheme = schemeOf(theme);
  // A theme fade in the middle writes inline colours that would hide the theme's own.
  root.removeAttribute('style');
  root.dataset.theme = theme;
  root.dataset.scheme = scheme;
  const read: Record<string, string> = {};
  const computed = getComputedStyle(root);
  for (const name of THEME_VARS) read[name] = computed.getPropertyValue(`--${name}`).trim();
  if (was.theme === undefined) delete root.dataset.theme;
  else root.dataset.theme = was.theme;
  if (was.scheme === undefined) delete root.dataset.scheme;
  else root.dataset.scheme = was.scheme;
  if (was.style === null) root.removeAttribute('style');
  else root.setAttribute('style', was.style);
  return sanitize(read, scheme);
}
