import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'lavender',
  scheme: 'light',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#f3f1f8', '#e9e6f2', '#5d4fb3'],
  name: { en: 'Lavender', es: 'Lavanda' },
  description: { en: 'A field blooms at dawn', es: 'Un campo florece al amanecer' },
};

export default theme;
