import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'foundry',
  scheme: 'light',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#ece3d3', '#e2d7c2', '#a8342a'],
  name: { en: 'Red Meets Blue', es: 'Rojo Contra Azul' },
  description: { en: 'Hold the point', es: 'Defiende el punto' },
};

export default theme;
