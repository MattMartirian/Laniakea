/** The one custom context menu that can be open at a time. */
import type { MenuContext, MenuTarget } from '../menu-actions';

interface OpenMenu {
  x: number;
  y: number;
  target: MenuTarget;
  ctx: MenuContext;
  /** Element that gets focus back when the menu closes. */
  returnFocus: HTMLElement | null;
}

class ContextMenuState {
  current = $state<OpenMenu | null>(null);

  open(x: number, y: number, target: MenuTarget, ctx: MenuContext): void {
    const focused = document.activeElement;
    this.current = {
      x,
      y,
      target,
      ctx,
      returnFocus: focused instanceof HTMLElement ? focused : null,
    };
  }

  /** Opens under an element, for the keyboard (Shift+F10, Menu key) and the ⋮ buttons. */
  openAt(anchor: HTMLElement, target: MenuTarget, ctx: MenuContext): void {
    const rect = anchor.getBoundingClientRect();
    this.open(rect.left + Math.min(rect.width, 24), rect.bottom, target, ctx);
  }

  close(): void {
    const focus = this.current?.returnFocus;
    this.current = null;
    focus?.focus();
  }
}

export const contextMenu = new ContextMenuState();

/** True where the browser's own menu must stay (copy, paste, spelling). */
export function wantsNativeMenu(target: EventTarget | null): boolean {
  return (
    target instanceof Element &&
    target.closest('input, textarea, select, [contenteditable="true"], dialog') !== null
  );
}
