import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'citrus',
  scheme: 'light',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#fbf7dc', '#f4eebd', '#3a7211'],
  name: { en: 'Citrus', es: 'Cítrico' },
  description: { en: 'Lemon cream and leaf green', es: 'Crema de limón y verde hoja' },
};

export default theme;
