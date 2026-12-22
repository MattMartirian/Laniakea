import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'campfire',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#0f1522', '#1d2740', '#ffb454'],
  name: { en: 'Campfire Loop', es: 'Bucle de la Fogata' },
  description: { en: 'One more loop by the fire', es: 'Un bucle más junto al fuego' },
};

export default theme;
