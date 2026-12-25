import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'terminal',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#100a02', '#251806', '#ffd24d'],
  name: { en: 'Terminal 80', es: 'Terminal 80' },
  description: { en: 'Amber phosphor and early PC colours', es: 'Fósforo ámbar y colores de los primeros PC' },
};

export default theme;
