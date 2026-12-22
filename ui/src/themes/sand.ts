import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'sand',
  scheme: 'light',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#f6f1e9', '#efe8dc', '#8f5233'],
  name: { en: 'Sand', es: 'Arena' },
  description: { en: 'Warm desert paper', es: 'Papel tibio de desierto' },
};

export default theme;
