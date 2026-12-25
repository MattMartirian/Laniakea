import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'prestige',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#121214', '#232327', '#dbb54b'],
  name: { en: 'Prestige', es: 'Prestigio' },
  description: { en: 'Charcoal, ivory and gold', es: 'Carbón, marfil y oro' },
};

export default theme;
