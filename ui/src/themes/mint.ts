import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'mint',
  scheme: 'light',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#eef5f1', '#e3eee8', '#2a6f53'],
  name: { en: 'Mint', es: 'Menta' },
  description: { en: 'Fresh air and new leaves', es: 'Aire fresco y hojas nuevas' },
};

export default theme;
