import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'hood',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#0f0b22', '#20184a', '#c58cf0'],
  name: { en: 'Violet Hood', es: 'Capucha Violeta' },
  description: { en: 'Control your power', es: 'Controla tu poder' },
};

export default theme;
