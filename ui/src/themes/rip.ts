import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'rip',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#130d0b', '#261917', '#ff7a3d'],
  name: { en: 'Invasion of Mars', es: 'Invasión a Marte' },
  description: { en: 'Rip and tear', es: 'Rasgar y desgarrar' },
};

export default theme;
