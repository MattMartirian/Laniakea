/**
 * Which screen layout is active. Prototype only: the "Test" switcher lets
 * the owner compare layouts live before one is chosen. Remembered locally.
 */
export const LAYOUT_IDS = ['classic', 'v2', 'shelf', 'command', 'inspector', 'tags', 'wall'] as const;

export type LayoutId = (typeof LAYOUT_IDS)[number];

const STORAGE_KEY = 'laniakea.layout';

function stored(): LayoutId {
  const value = localStorage.getItem(STORAGE_KEY);
  return LAYOUT_IDS.includes(value as LayoutId) ? (value as LayoutId) : 'classic';
}

class LayoutChoice {
  id = $state<LayoutId>(stored());

  set(id: LayoutId): void {
    this.id = id;
    localStorage.setItem(STORAGE_KEY, id);
  }
}

export const layout = new LayoutChoice();
