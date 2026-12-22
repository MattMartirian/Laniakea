import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'forest',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#171c1a', '#252d29', '#9fd3b4'],
  name: { en: 'Forest', es: 'Bosque' },
  description: { en: 'A clearing among the trees', es: 'Un claro entre los árboles' },
};

export default theme;
