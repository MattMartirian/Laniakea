/** The viewers' keyboard shortcuts: the defaults of `shortcuts.ts` and what the user changed. */
import { SHORTCUTS, comboProblem, formatCombo, matches, parseSaved, sameCombo, type Combo, type ComboProblem, type ShortcutDef } from '../shortcuts';

const KEY = 'laniakea.shortcuts';

export type SetResult = { ok: true } | { ok: false; problem: ComboProblem } | { ok: false; conflict: string };

class Shortcuts {
  /** Only the combinations that differ from the default. */
  custom = $state<Record<string, Combo>>(parseSaved(localStorage.getItem(KEY)));

  combo(id: string): Combo {
    return this.custom[id] ?? (SHORTCUTS.find((d) => d.id === id) as ShortcutDef).combo;
  }

  /** "Ctrl + F": the current combination, for tooltips and the settings. */
  label(id: string): string {
    return formatCombo(this.combo(id));
  }

  isCustom(id: string): boolean {
    return id in this.custom;
  }

  /** The shortcut a keyboard event triggers, if any. */
  match(event: KeyboardEvent): string | null {
    return SHORTCUTS.find((d) => matches(this.combo(d.id), event))?.id ?? null;
  }

  /** Which other shortcut already uses this combination. */
  conflictWith(id: string, combo: Combo): string | null {
    return SHORTCUTS.find((d) => d.id !== id && sameCombo(this.combo(d.id), combo))?.id ?? null;
  }

  set(id: string, combo: Combo): SetResult {
    const problem = comboProblem(combo);
    if (problem) return { ok: false, problem };
    const conflict = this.conflictWith(id, combo);
    if (conflict) return { ok: false, conflict };
    const def = SHORTCUTS.find((d) => d.id === id) as ShortcutDef;
    const next = { ...this.custom };
    if (sameCombo(def.combo, combo)) delete next[id];
    else next[id] = combo;
    this.save(next);
    return { ok: true };
  }

  reset(id: string): void {
    const next = { ...this.custom };
    delete next[id];
    this.save(next);
  }

  resetAll(): void {
    this.save({});
  }

  private save(next: Record<string, Combo>): void {
    this.custom = next;
    if (Object.keys(next).length === 0) localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, JSON.stringify(next));
  }
}

export const shortcuts = new Shortcuts();

/** A tooltip with the shortcut it has now: "Mute (Ctrl + M)". */
export function hint(text: string, id: string): string {
  return `${text} (${shortcuts.label(id)})`;
}
