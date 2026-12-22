import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'ocean',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#151b22', '#222c37', '#94c4ee'],
  name: { en: 'Ocean', es: 'Océano' },
  description: { en: 'Deep-sea calm', es: 'Calma de mar profundo' },
};

export default theme;
