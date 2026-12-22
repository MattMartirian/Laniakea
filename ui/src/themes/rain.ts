import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'rain',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#050a06', '#101b12', '#3dff6e'],
  name: { en: 'Green Rain', es: 'Lluvia Verde' },
  description: { en: 'Follow the white rabbit', es: 'Sigue al conejo blanco' },
};

export default theme;
