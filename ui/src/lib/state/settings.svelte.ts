/** Appearance and behavior settings. They hold no library data, so localStorage is fine. */

export type Theme = 'dark' | 'light';
const STORAGE_KEY = 'laniakea.theme';
const ASK_DELETE_KEY = 'laniakea.askBeforeDelete';
const JOBS_POPUP_KEY = 'laniakea.showJobsPopup';

/** Reads an on/off setting that defaults to on. */
function readOn(key: string): boolean {
  return localStorage.getItem(key) !== 'off';
}

function writeOn(key: string, on: boolean): void {
  if (on) localStorage.removeItem(key);
  else localStorage.setItem(key, 'off');
}

class Settings {
  theme = $state<Theme>(localStorage.getItem(STORAGE_KEY) === 'light' ? 'light' : 'dark');
  /** Confirm before sending things to the trash. */
  askBeforeDelete = $state(readOn(ASK_DELETE_KEY));
  /** The pop-up that follows imports and deletes. The header icon always shows. */
  showJobsPopup = $state(readOn(JOBS_POPUP_KEY));

  setTheme(theme: Theme): void {
    this.theme = theme;
    localStorage.setItem(STORAGE_KEY, theme);
  }

  setAskBeforeDelete(on: boolean): void {
    this.askBeforeDelete = on;
    writeOn(ASK_DELETE_KEY, on);
  }

  setShowJobsPopup(on: boolean): void {
    this.showJobsPopup = on;
    writeOn(JOBS_POPUP_KEY, on);
  }
}

export const settings = new Settings();
