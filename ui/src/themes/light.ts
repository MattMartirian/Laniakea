import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'light',
  scheme: 'light',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#f5f6f9', '#eef0f5', '#4152d9'],
  name: { en: 'Laniakea Light', es: 'Laniakea Claro' },
  description: { en: 'The same supercluster, in full daylight', es: 'El mismo supercúmulo, a plena luz' },
};

export default theme;
