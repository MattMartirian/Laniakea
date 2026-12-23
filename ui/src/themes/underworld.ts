import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'underworld',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#17101a', '#2d1a26', '#e6b85c'],
  name: { en: 'Underworld Escape', es: 'Fuga del Inframundo' },
  description: { en: 'Death is only the start', es: 'La muerte es solo el comienzo' },
};

export default theme;
