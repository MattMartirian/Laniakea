import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'chamber',
  scheme: 'light',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#e9edf0', '#dde3e8', '#a84007'],
  name: { en: 'Test Chamber', es: 'Cámara de Pruebas' },
  description: { en: 'The cake is a lie', es: 'El pastel es mentira' },
};

export default theme;
