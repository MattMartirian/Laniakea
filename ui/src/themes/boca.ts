import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'boca',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#050e24', '#10244f', '#fcb913'],
  name: { en: 'Blue and Gold', es: 'Azul y Oro' },
  description: { en: 'Deep navy with a gold edge', es: 'Azul profundo con filo dorado' },
};

export default theme;
