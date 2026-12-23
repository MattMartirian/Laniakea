/**
 * Translations (GDD rule 7): every UI string comes from a locale file.
 * English is the source of truth; missing keys fall back to it.
 */
import en from './en.json';
import es from './es.json';

export type Locale = 'en' | 'es';
type Messages = Record<string, string>;

const MESSAGES: Record<Locale, Messages> = { en, es };
const STORAGE_KEY = 'laniakea.locale';

export const LOCALES: { id: Locale; label: string }[] = [
  { id: 'en', label: 'English' },
  { id: 'es', label: 'Español' },
];

function detect(): Locale {
  const stored = localStorage.getItem(STORAGE_KEY);
  if (stored === 'en' || stored === 'es') return stored;
  return navigator.language.toLowerCase().startsWith('es') ? 'es' : 'en';
}

class I18n {
  locale = $state<Locale>(detect());

  set(locale: Locale): void {
    this.locale = locale;
    localStorage.setItem(STORAGE_KEY, locale);
    document.documentElement.lang = locale;
  }
}

export const i18n = new I18n();

function formatParam(value: string | number): string {
  return typeof value === 'number' ? value.toLocaleString(i18n.locale) : value;
}

/** Whether a key has a text, in the current language or in English. */
export function hasKey(key: string): boolean {
  return MESSAGES[i18n.locale][key] !== undefined || (en as Messages)[key] !== undefined;
}

/**
 * Translates a key. `{name}` placeholders are replaced from params.
 * When params has a numeric `count`, the key `<key>.<plural form>` is tried first.
 */
export function t(key: string, params: Record<string, string | number> = {}): string {
  const messages = MESSAGES[i18n.locale];
  let template: string | undefined;
  if (typeof params.count === 'number') {
    const form = new Intl.PluralRules(i18n.locale).select(params.count);
    // Forms such as Spanish "many" fall back to "other" when not translated.
    template = messages[`${key}.${form}`] ?? messages[`${key}.other`];
  }
  template ??= messages[key] ?? (en as Messages)[key];
  if (template === undefined) {
    if (import.meta.env.DEV) console.warn(`[i18n] missing key: ${key}`);
    return key;
  }
  return template.replace(/\{(\w+)\}/g, (match, name: string) =>
    name in params ? formatParam(params[name]) : match,
  );
}
