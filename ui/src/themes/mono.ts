import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'mono',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#000000', '#161616', '#ffffff'],
  name: { en: 'Monochrome', es: 'Monocromo' },
  description: { en: 'Only your files in colour', es: 'Solo tus archivos tienen color' },
};

export default theme;
