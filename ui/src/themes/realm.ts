import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'realm',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#12100d', '#25211a', '#9ad1c8'],
  name: { en: 'Hidden Realm', es: 'Reino Oculto' },
  description: { en: 'Ancient light between the trees', es: 'Luz antigua entre los árboles' },
};

export default theme;
