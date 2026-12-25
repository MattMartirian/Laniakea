import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'sakura',
  scheme: 'light',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#fff3f6', '#fbe3ea', '#b8366d'],
  name: { en: 'Sakura', es: 'Sakura' },
  description: { en: 'Blossom pink on plum wood', es: 'Rosa de cerezo sobre madera de ciruelo' },
};

export default theme;
