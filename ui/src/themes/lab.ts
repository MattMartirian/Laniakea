import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'lab',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#12191a', '#202c2d', '#f4d03f'],
  name: { en: 'Blue Sky Lab', es: 'Laboratorio Cielo Azul' },
  description: { en: 'Say my name', es: 'Di mi nombre' },
};

export default theme;
