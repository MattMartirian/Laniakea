import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'beskar',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#14181a', '#252c2e', '#d89a58'],
  name: { en: 'Beskar Steel', es: 'Acero Beskar' },
  description: { en: 'This is the way', es: 'Este es el camino' },
};

export default theme;
