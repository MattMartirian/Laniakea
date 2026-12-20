/** Appearance settings. They hold no library data, so localStorage is fine. */

export type Theme = 'dark' | 'light';
const STORAGE_KEY = 'laniakea.theme';

class Settings {
  theme = $state<Theme>(localStorage.getItem(STORAGE_KEY) === 'light' ? 'light' : 'dark');

  setTheme(theme: Theme): void {
    this.theme = theme;
    localStorage.setItem(STORAGE_KEY, theme);
  }
}

export const settings = new Settings();
