/** Which right-click actions are shown, and in what order. User setting. */
import { MENU_ACTIONS, type MenuTarget } from '../menu-actions';

export interface MenuEntry {
  id: string;
  enabled: boolean;
}

type MenuConfig = Record<MenuTarget, MenuEntry[]>;

const STORAGE_KEY = 'laniakea.menus';
export const MENU_TARGETS: MenuTarget[] = ['item', 'folder', 'background'];

function defaults(target: MenuTarget): MenuEntry[] {
  return MENU_ACTIONS[target].map((a) => ({ id: a.id, enabled: true }));
}

/** Keeps the saved order, drops unknown ids and appends actions added later. */
function load(): MenuConfig {
  let saved: Partial<MenuConfig> = {};
  try {
    saved = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? '{}');
  } catch {
    saved = {};
  }
  const config = {} as MenuConfig;
  for (const target of MENU_TARGETS) {
    const known = new Set(MENU_ACTIONS[target].map((a) => a.id));
    const kept = (saved[target] ?? []).filter((e) => known.has(e.id));
    const missing = defaults(target).filter((d) => !kept.some((e) => e.id === d.id));
    config[target] = [...kept, ...missing];
  }
  return config;
}

class Menus {
  config = $state<MenuConfig>(load());

  private save(): void {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(this.config));
  }

  toggle(target: MenuTarget, id: string): void {
    const entry = this.config[target].find((e) => e.id === id);
    if (entry) entry.enabled = !entry.enabled;
    this.save();
  }

  move(target: MenuTarget, id: string, delta: -1 | 1): void {
    const list = this.config[target];
    const from = list.findIndex((e) => e.id === id);
    const to = from + delta;
    if (from < 0 || to < 0 || to >= list.length) return;
    [list[from], list[to]] = [list[to], list[from]];
    this.save();
  }

  reset(target: MenuTarget): void {
    this.config[target] = defaults(target);
    this.save();
  }
}

export const menus = new Menus();
