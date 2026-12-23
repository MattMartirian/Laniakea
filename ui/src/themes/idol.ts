import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'idol',
  scheme: 'light',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#eef8f8', '#e0f0f0', '#0b7680'],
  name: { en: 'Teal Idol', es: 'Ídolo Turquesa' },
  description: { en: 'Sing along', es: 'Canta conmigo' },
};

export default theme;
