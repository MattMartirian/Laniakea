import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'escarcha',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#000000', '#0e131c', '#95b4f1'],
  name: { en: 'Frost', es: 'Escarcha' },
  description: { en: 'Ice on black', es: 'Hielo sobre negro' },
};

export default theme;
