import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'freighter',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#0c1210', '#1a2622', '#c9b98a'],
  name: { en: 'Deep Space Freighter', es: 'Carguero Espacial' },
  description: { en: 'No one can hear you', es: 'Nadie puede oírte' },
};

export default theme;
