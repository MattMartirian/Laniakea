import type { ThemeInfo } from '../lib/themes';

const theme: ThemeInfo = {
  id: 'signal',
  scheme: 'dark',
  /** Background, surface and accent, only for the swatch in Settings. `npm run check:themes` keeps them equal to the CSS. */
  swatch: ['#10151a', '#1e272f', '#e8665f'],
  name: { en: 'Lost Signal', es: 'Señal Perdida' },
  description: { en: 'Remember your promise', es: 'Recuerda tu promesa' },
};

export default theme;
