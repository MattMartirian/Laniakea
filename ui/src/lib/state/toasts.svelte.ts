/** Short status messages, announced to screen readers by the Toasts component. */

export interface Toast {
  id: number;
  text: string;
  /** One button on the message, such as Undo. It closes the message when pressed. */
  action?: { label: string; run: () => void | Promise<void> };
}

const LIFETIME_MS = 3500;
/** A message with a button stays long enough to read it and decide. */
const ACTION_LIFETIME_MS = 10_000;
let nextId = 1;

class Toasts {
  list = $state<Toast[]>([]);

  show(text: string, action?: Toast['action']): void {
    const toast: Toast = { id: nextId++, text, action };
    this.list = [...this.list.slice(-2), toast];
    setTimeout(() => this.dismiss(toast.id), action ? ACTION_LIFETIME_MS : LIFETIME_MS);
  }

  clear(): void {
    this.list = [];
  }

  dismiss(id: number): void {
    this.list = this.list.filter((t) => t.id !== id);
  }
}

export const toasts = new Toasts();
