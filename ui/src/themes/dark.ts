import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'dark',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#111318', '#1e222b', '#8f9dff'],
  name: { en: 'Laniakea', es: 'Laniakea' },
  description: { en: 'Feel at home in your local supercluster', es: 'Siéntete en tu supercúmulo local' },
};

export default theme;
