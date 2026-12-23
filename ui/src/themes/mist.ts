import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'mist',
  scheme: 'light',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#f1f4f8', '#e5ebf2', '#3a62a0'],
  name: { en: 'Eternal Mist', es: 'Bruma Eterna' },
  description: { en: 'A long road ahead', es: 'Un largo camino por delante' },
};

export default theme;
