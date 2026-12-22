import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'grid',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#04090f', '#0e1c29', '#4de6ff'],
  name: { en: 'The Grid', es: 'La Rejilla' },
  description: { en: 'Fight for the users', es: 'Luchan por los usuarios' },
};

export default theme;
