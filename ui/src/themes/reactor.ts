import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'reactor',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#131314', '#262427', '#f0705e'],
  name: { en: 'Arc Reactor', es: 'Reactor Arc' },
  description: { en: 'Suit up', es: 'Ponte la armadura' },
};

export default theme;
