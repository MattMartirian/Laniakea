import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'stage',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#0f0d13', '#211a29', '#ff6b88'],
  name: { en: 'Crimson Stage', es: 'Escenario Carmesí' },
  description: { en: 'Step into the spotlight', es: 'Entra en el foco' },
};

export default theme;
