import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'jumpsuit',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#121214', '#232327', '#f4d52d'],
  name: { en: 'Yellow Jumpsuit', es: 'Traje Amarillo' },
  description: { en: 'Revenge is best served cold', es: 'La venganza se sirve fría' },
};

export default theme;
