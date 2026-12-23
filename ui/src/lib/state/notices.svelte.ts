/**
 * Questions and news that wait for the user in the jobs widget, next to the imports:
 * "this tag has no files, keep it?". Each notice has a text and the buttons that answer it.
 */

export interface NoticeAction {
  label: string;
  run: () => void | Promise<void>;
}

export interface Notice {
  id: number;
  text: string;
  actions: NoticeAction[];
  /** In the popup. After a while it leaves the popup but still waits in the tasks list. */
  popup: boolean;
}

/** How long a notice stays in the popup before it moves to the tasks list. */
const POPUP_MS = 12000;

class Notices {
  list = $state<Notice[]>([]);
  private next = 1;

  /** Shows a notice. Answering any button closes it. */
  ask(text: string, actions: NoticeAction[]): void {
    const id = this.next++;
    const close = () => this.close(id);
    this.list = [
      ...this.list,
      {
        id,
        text,
        popup: true,
        actions: actions.map((a) => ({
          label: a.label,
          run: async () => {
            close();
            await a.run();
          },
        })),
      },
    ];
    setTimeout(() => {
      const notice = this.list.find((n) => n.id === id);
      if (notice) notice.popup = false;
    }, POPUP_MS);
  }

  /** Takes a notice out of the popup without answering it: it keeps waiting in the tasks list. */
  postpone(id: number): void {
    const notice = this.list.find((n) => n.id === id);
    if (notice) notice.popup = false;
  }

  close(id: number): void {
    this.list = this.list.filter((n) => n.id !== id);
  }
}

export const notices = new Notices();
