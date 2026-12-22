import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'dusk',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#1b1a22', '#2a2735', '#b9a7f0'],
  name: { en: 'Dusk', es: 'Crepúsculo' },
  description: { en: 'The hour when everything settles', es: 'La hora en que todo se calma' },
};

export default theme;
