import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'spacejazz',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#0e1a22', '#1c2f3b', '#e0bc53'],
  name: { en: 'Space Jazz', es: 'Jazz Espacial' },
  description: { en: 'See you, space cowboy', es: 'Nos vemos, vaquero espacial' },
};

export default theme;
