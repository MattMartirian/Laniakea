import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'plastic',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#0a1730', '#172b56', '#6fc4dd'],
  name: { en: 'Plastic Shore', es: 'Costa de Plástico' },
  description: { en: 'Welcome to the island', es: 'Bienvenido a la isla' },
};

export default theme;
