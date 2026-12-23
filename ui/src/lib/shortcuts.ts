/**
 * The keyboard shortcuts of the viewers. A shortcut is a combination: at least one modifier (Ctrl, Alt, Shift or
 * Meta) and one key. Bare keys are never shortcuts, so typing in a field and the focused controls keep their keys.
 */

export interface Combo {
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
  meta: boolean;
  key: string;
}

export type ShortcutScope = 'viewer' | 'video';

export interface ShortcutDef {
  id: string;
  scope: ShortcutScope;
  combo: Combo;
}

const c = (key: string, ...mods: ('ctrl' | 'alt' | 'shift' | 'meta')[]): Combo => ({
  ctrl: mods.includes('ctrl'),
  alt: mods.includes('alt'),
  shift: mods.includes('shift'),
  meta: mods.includes('meta'),
  key,
});

/** Every shortcut, with the combination it starts with. The order is the order of the settings list. */
export const SHORTCUTS: readonly ShortcutDef[] = [
  { id: 'prevFile', scope: 'viewer', combo: c('PageUp', 'ctrl') },
  { id: 'nextFile', scope: 'viewer', combo: c('PageDown', 'ctrl') },
  { id: 'info', scope: 'viewer', combo: c('i', 'ctrl') },
  { id: 'advanced', scope: 'viewer', combo: c('a', 'ctrl', 'shift') },
  { id: 'compare', scope: 'viewer', combo: c('e', 'ctrl') },
  { id: 'zoomIn', scope: 'viewer', combo: c('=', 'ctrl') },
  { id: 'zoomOut', scope: 'viewer', combo: c('-', 'ctrl') },
  { id: 'zoomFit', scope: 'viewer', combo: c('0', 'ctrl') },
  { id: 'rotate', scope: 'viewer', combo: c('r', 'ctrl') },
  { id: 'pixelArt', scope: 'viewer', combo: c('p', 'ctrl') },
  { id: 'fullscreen', scope: 'viewer', combo: c('f', 'ctrl') },
  { id: 'immersive', scope: 'viewer', combo: c('f', 'ctrl', 'shift') },
  { id: 'playPause', scope: 'video', combo: c('Space', 'ctrl') },
  { id: 'skipBack', scope: 'video', combo: c('ArrowLeft', 'ctrl', 'shift') },
  { id: 'skipForward', scope: 'video', combo: c('ArrowRight', 'ctrl', 'shift') },
  { id: 'framePrev', scope: 'video', combo: c('ArrowLeft', 'ctrl') },
  { id: 'frameNext', scope: 'video', combo: c('ArrowRight', 'ctrl') },
  { id: 'speedDown', scope: 'video', combo: c('[', 'ctrl') },
  { id: 'speedUp', scope: 'video', combo: c(']', 'ctrl') },
  { id: 'speedReset', scope: 'video', combo: c('\\', 'ctrl') },
  { id: 'reverse', scope: 'video', combo: c('Space', 'ctrl', 'shift') },
  { id: 'section', scope: 'video', combo: c('l', 'ctrl') },
  { id: 'mark', scope: 'video', combo: c('b', 'ctrl') },
  { id: 'volumeUp', scope: 'video', combo: c('ArrowUp', 'ctrl') },
  { id: 'volumeDown', scope: 'video', combo: c('ArrowDown', 'ctrl') },
  { id: 'mute', scope: 'video', combo: c('m', 'ctrl') },
  { id: 'goto', scope: 'video', combo: c('g', 'ctrl') },
];

/** Keys that are only a modifier: pressing one alone does not make a combination. */
const MODIFIER_KEYS = new Set(['Control', 'Alt', 'Shift', 'Meta', 'AltGraph', 'OS']);

/** Combinations the system or the window own. A shortcut cannot take them. */
const RESERVED: Combo[] = [
  c('F4', 'alt'),
  c('w', 'ctrl'),
  c('q', 'ctrl'),
  c('F12'),
  c('i', 'ctrl', 'shift'),
  c('Tab', 'ctrl'),
  c('Tab', 'ctrl', 'shift'),
  c('Tab', 'alt'),
  c('Escape', 'ctrl'),
];

/** A key as it is stored: letters in lower case, the space bar as "Space", "+" and "=" as the same key. */
export function normalizeKey(key: string): string {
  if (key === ' ') return 'Space';
  if (key === '+') return '=';
  return key.length === 1 ? key.toLowerCase() : key;
}

/** Whether the Shift modifier tells combinations apart for this key: letters and named keys, not symbols or digits. */
function shiftMatters(key: string): boolean {
  return key.length > 1 || /\p{L}/u.test(key);
}

export function comboFromEvent(event: KeyboardEvent): Combo | null {
  if (MODIFIER_KEYS.has(event.key)) return null;
  const key = normalizeKey(event.key);
  return { ctrl: event.ctrlKey, alt: event.altKey, shift: shiftMatters(key) ? event.shiftKey : false, meta: event.metaKey, key };
}

export function sameCombo(a: Combo, b: Combo): boolean {
  return a.key === b.key && a.ctrl === b.ctrl && a.alt === b.alt && a.meta === b.meta && a.shift === b.shift;
}

/** Whether a keyboard event is this combination. */
export function matches(combo: Combo, event: KeyboardEvent): boolean {
  const pressed = comboFromEvent(event);
  return pressed !== null && sameCombo(combo, pressed);
}

export type ComboProblem = 'noModifier' | 'reserved';

/** Why a combination cannot be a shortcut, or null when it can. */
export function comboProblem(combo: Combo): ComboProblem | null {
  if (!combo.ctrl && !combo.alt && !combo.shift && !combo.meta) return 'noModifier';
  // Shift alone with a letter is just a capital letter.
  if (combo.shift && !combo.ctrl && !combo.alt && !combo.meta && combo.key.length === 1) return 'noModifier';
  if (RESERVED.some((r) => sameCombo(r, combo))) return 'reserved';
  return null;
}

const KEY_NAMES: Record<string, string> = {
  ArrowLeft: '←',
  ArrowRight: '→',
  ArrowUp: '↑',
  ArrowDown: '↓',
  Space: 'Space',
  '=': '+',
  Escape: 'Esc',
  PageUp: 'PgUp',
  PageDown: 'PgDn',
};

/** "Ctrl + Shift + ←", for the settings and the tooltips. */
export function formatCombo(combo: Combo): string {
  const parts: string[] = [];
  if (combo.ctrl) parts.push('Ctrl');
  if (combo.alt) parts.push('Alt');
  if (combo.shift) parts.push('Shift');
  if (combo.meta) parts.push('Win');
  parts.push(KEY_NAMES[combo.key] ?? (combo.key.length === 1 ? combo.key.toUpperCase() : combo.key));
  return parts.join(' + ');
}

/** Reads saved combinations, dropping anything that is not a valid combination of a known shortcut. */
export function parseSaved(raw: string | null): Record<string, Combo> {
  const out: Record<string, Combo> = {};
  if (!raw) return out;
  let data: unknown;
  try {
    data = JSON.parse(raw);
  } catch {
    return out;
  }
  if (typeof data !== 'object' || data === null) return out;
  for (const def of SHORTCUTS) {
    const v = (data as Record<string, unknown>)[def.id] as Partial<Combo> | undefined;
    if (!v || typeof v.key !== 'string' || v.key.length === 0 || v.key.length > 12) continue;
    const combo: Combo = { ctrl: v.ctrl === true, alt: v.alt === true, shift: v.shift === true, meta: v.meta === true, key: normalizeKey(v.key) };
    if (comboProblem(combo) === null) out[def.id] = combo;
  }
  return out;
}
