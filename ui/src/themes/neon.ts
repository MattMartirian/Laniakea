import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'neon',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#170f2b', '#2a1c4a', '#ff7ad1'],
  name: { en: 'Neon Drive', es: 'Neón Nocturno' },
  description: { en: 'Drive all night', es: 'Conduce toda la noche' },
};

export default theme;
