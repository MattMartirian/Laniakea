import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'rose',
  scheme: 'light',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#f8f1f2', '#f0e4e6', '#a0405b'],
  name: { en: 'Rose', es: 'Rosa' },
  description: { en: 'A soft sunrise', es: 'Un amanecer suave' },
};

export default theme;
