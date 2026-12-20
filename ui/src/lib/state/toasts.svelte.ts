/** Short status messages, announced to screen readers by the Toasts component. */

export interface Toast {
  id: number;
  text: string;
}

const LIFETIME_MS = 3500;
let nextId = 1;

class Toasts {
  list = $state<Toast[]>([]);

  show(text: string): void {
    const toast = { id: nextId++, text };
    this.list = [...this.list.slice(-2), toast];
    setTimeout(() => this.dismiss(toast.id), LIFETIME_MS);
  }

  dismiss(id: number): void {
    this.list = this.list.filter((t) => t.id !== id);
  }
}

export const toasts = new Toasts();
