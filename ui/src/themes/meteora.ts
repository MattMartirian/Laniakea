import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'meteora',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#1a1917', '#2c2a28', '#d1ac7d'],
  name: { en: 'Urban Erosion', es: 'Erosión Urbana' },
  description: { en: 'One step closer', es: 'Un paso más cerca' },
};

export default theme;
