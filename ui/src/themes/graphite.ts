import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'graphite',
  scheme: 'light',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#f4f4f2', '#ebebe8', '#2f3440'],
  name: { en: 'Graphite', es: 'Grafito' },
  description: { en: 'Pencil on white paper', es: 'Lápiz sobre papel blanco' },
};

export default theme;
