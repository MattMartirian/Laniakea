import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'wings',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#0a1012', '#192629', '#e0975c'],
  name: { en: 'Metal Wings', es: 'Alas de Metal' },
  description: { en: 'Louder than ever', es: 'Más fuerte que nunca' },
};

export default theme;
