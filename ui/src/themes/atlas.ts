import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'atlas',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#0e1a22', '#1c2f3b', '#66b6c4'],
  name: { en: 'Atlas', es: 'Atlas' },
  description: { en: 'A chart table by lamplight', es: 'Una mesa de cartas a la luz de una lámpara' },
};

export default theme;
