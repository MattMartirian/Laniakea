import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'atlas',
  scheme: 'light',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#e6d9bb', '#e2d5b4', '#1c5a70'],
  name: { en: 'Atlas', es: 'Atlas' },
  description: { en: 'Ink and sea on old paper', es: 'Tinta y mar sobre papel viejo' },
};

export default theme;
