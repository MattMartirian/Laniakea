import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'vader',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#0a0a0c', '#19191d', '#ff4a3d'],
  name: { en: 'The Dark Side', es: 'El Lado Oscuro' },
  description: { en: 'Join the dark side', es: 'Únete al lado oscuro' },
};

export default theme;
