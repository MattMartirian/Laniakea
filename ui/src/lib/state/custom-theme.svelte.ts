/**
 * The user's own theme: its colours and scheme, kept in localStorage and written to a style sheet of its own, so the
 * theme works like any other (a rule on `data-theme='custom'`) and the theme fade blends into it. Whatever is stored
 * passes `sanitize` on the way in and on the way out. Also whether the builder screen shows its edits on the whole
 * app as they happen, or only in its own preview until they are applied.
 */
import { type CustomColors, baseColors, customCss, isScheme, sanitize } from '../custom-theme';
import type { Scheme } from '../themes';

const KEY = 'laniakea.customTheme';
const LIVE_KEY = 'laniakea.customThemeLive';

function load(): { scheme: Scheme; colors: CustomColors } {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(KEY) ?? 'null');
    const raw = typeof saved === 'object' && saved !== null ? (saved as Record<string, unknown>) : {};
    const scheme: Scheme = isScheme(raw.scheme) ? raw.scheme : 'dark';
    return { scheme, colors: sanitize(raw.colors, scheme) };
  } catch {
    return { scheme: 'dark', colors: baseColors('dark') };
  }
}

class CustomTheme {
  scheme = $state<Scheme>('dark');
  colors = $state<CustomColors>(baseColors('dark'));
  /** The builder shows its edits on the whole app at once (on), or only in its preview until applied (off). */
  live = $state(localStorage.getItem(LIVE_KEY) === 'on');
  /** The builder screen is open. */
  open = $state(false);
  private style: HTMLStyleElement | null = null;

  constructor() {
    const saved = load();
    this.scheme = saved.scheme;
    this.colors = saved.colors;
    this.install();
  }

  /** Keeps these colours, writes them to the page and remembers them. */
  save(colors: CustomColors, scheme: Scheme): void {
    this.scheme = isScheme(scheme) ? scheme : 'dark';
    this.colors = sanitize(colors, this.scheme);
    try {
      localStorage.setItem(KEY, JSON.stringify({ scheme: this.scheme, colors: this.colors }));
    } catch {
      // Without storage the colours last until the app closes.
    }
    this.install();
  }

  /** Shows these colours on the page without remembering them (a live edit, until it is saved or put back). */
  show(colors: CustomColors, scheme: Scheme): void {
    this.write(sanitize(colors, scheme), scheme);
  }

  setLive(on: boolean): void {
    this.live = on;
    localStorage.setItem(LIVE_KEY, on ? 'on' : 'off');
  }

  /** Writes the saved colours to the page. */
  install(): void {
    this.write(this.colors, this.scheme);
  }

  private write(colors: CustomColors, scheme: Scheme): void {
    if (typeof document === 'undefined') return;
    if (!this.style) {
      this.style = document.createElement('style');
      this.style.id = 'custom-theme';
      document.head.appendChild(this.style);
    }
    this.style.textContent = customCss(colors, scheme);
    const root = document.documentElement;
    if (root.dataset.theme === 'custom') root.dataset.scheme = scheme;
  }
}

export const customTheme = new CustomTheme();
