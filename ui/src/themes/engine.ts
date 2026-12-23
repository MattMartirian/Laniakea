import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'engine',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#1a0a0c', '#301619', '#ff7a4a'],
  name: { en: 'Blood Engine', es: 'Motor de Sangre' },
  description: { en: 'Pull the cord', es: 'Tira de la cuerda' },
};

export default theme;
