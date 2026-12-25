/**
 * The themes the user builds ("Build your own theme"): each has a name, a scheme and its colours, kept in localStorage
 * and written to a style sheet of their own, so such a theme works like any other (a rule on its `data-theme`) and the
 * theme fade blends into it. Whatever is stored passes the same validation on the way in and on the way out. Also the
 * builder's own state: which theme it edits (or a new one) and whether it shows its edits on the whole app as they happen.
 */
import { type CustomColors, cleanName, customCss, isScheme, isUserThemeId, sanitize } from '../custom-theme';
import type { Scheme } from '../themes';

const KEY = 'laniakea.userThemes';
const LIVE_KEY = 'laniakea.userThemesLive';
/** The id the builder gives the draft it shows on the whole app while a theme is edited. */
export const DRAFT_ID = 'draft';
const MAX_THEMES = 24;

export interface UserTheme {
  id: string;
  name: string;
  scheme: Scheme;
  colors: CustomColors;
}

function load(): UserTheme[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(KEY) ?? '[]');
    if (!Array.isArray(saved)) return [];
    const seen = new Set<string>();
    const out: UserTheme[] = [];
    for (const raw of saved.slice(0, MAX_THEMES)) {
      if (typeof raw !== 'object' || raw === null) continue;
      const r = raw as Record<string, unknown>;
      if (!isUserThemeId(r.id) || r.id === DRAFT_ID || seen.has(r.id)) continue;
      const scheme: Scheme = isScheme(r.scheme) ? r.scheme : 'dark';
      seen.add(r.id);
      out.push({ id: r.id, name: cleanName(r.name) || 'Theme', scheme, colors: sanitize(r.colors, scheme) });
    }
    return out;
  } catch {
    return [];
  }
}

function newId(taken: Set<string>): string {
  for (;;) {
    const id = `my-${Math.random().toString(36).slice(2, 8).padEnd(6, '0')}`;
    if (!taken.has(id)) return id;
  }
}

class UserThemes {
  list = $state<UserTheme[]>(load());
  /** The builder is open: the id of the theme it edits, or null for a new one. Undefined when it is closed. */
  builder = $state<{ id: string | null } | undefined>(undefined);
  /** The builder shows its edits on the whole app at once (on), or only in its preview until applied (off). */
  live = $state(localStorage.getItem(LIVE_KEY) === 'on');
  private style: HTMLStyleElement | null = null;
  private draftCss = '';

  constructor() {
    this.render();
  }

  get full(): boolean {
    return this.list.length >= MAX_THEMES;
  }

  find(id: string): UserTheme | undefined {
    return this.list.find((x) => x.id === id);
  }

  /** Keeps a new theme and returns its id. */
  add(name: string, scheme: Scheme, colors: CustomColors): string {
    const id = newId(new Set(this.list.map((x) => x.id)));
    const clean: Scheme = isScheme(scheme) ? scheme : 'dark';
    this.list = [...this.list, { id, name: cleanName(name) || 'Theme', scheme: clean, colors: sanitize(colors, clean) }].slice(0, MAX_THEMES);
    this.persist();
    return id;
  }

  update(id: string, name: string, scheme: Scheme, colors: CustomColors): void {
    const clean: Scheme = isScheme(scheme) ? scheme : 'dark';
    this.list = this.list.map((x) => (x.id === id ? { id, name: cleanName(name) || x.name, scheme: clean, colors: sanitize(colors, clean) } : x));
    this.persist();
  }

  remove(id: string): void {
    this.list = this.list.filter((x) => x.id !== id);
    this.persist();
  }

  setLive(on: boolean): void {
    this.live = on;
    localStorage.setItem(LIVE_KEY, on ? 'on' : 'off');
  }

  /** Puts these colours on the whole app as a draft, without keeping them. */
  showDraft(colors: CustomColors, scheme: Scheme): void {
    const clean: Scheme = isScheme(scheme) ? scheme : 'dark';
    this.draftCss = customCss(sanitize(colors, clean), clean, DRAFT_ID);
    this.render();
    const root = document.documentElement;
    root.dataset.theme = DRAFT_ID;
    root.dataset.scheme = clean;
  }

  /** Takes the draft rule away. The caller puts the real theme back on the page. */
  clearDraft(): void {
    this.draftCss = '';
    this.render();
  }

  private persist(): void {
    try {
      localStorage.setItem(KEY, JSON.stringify(this.list));
    } catch {
      // Without storage the themes last until the app closes.
    }
    this.render();
  }

  private render(): void {
    if (typeof document === 'undefined') return;
    if (!this.style) {
      this.style = document.createElement('style');
      this.style.id = 'user-themes';
      document.head.appendChild(this.style);
    }
    this.style.textContent = this.list.map((x) => customCss(x.colors, x.scheme, x.id)).join('') + this.draftCss;
    // The theme on screen may be one of these, edited just now.
    const root = document.documentElement;
    const own = this.find(root.dataset.theme ?? '');
    if (own) root.dataset.scheme = own.scheme;
  }
}

export const userThemes = new UserThemes();
