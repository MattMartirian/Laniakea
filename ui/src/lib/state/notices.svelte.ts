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
}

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
        actions: actions.map((a) => ({
          label: a.label,
          run: async () => {
            close();
            await a.run();
          },
        })),
      },
    ];
  }

  close(id: number): void {
    this.list = this.list.filter((n) => n.id !== id);
  }
}

export const notices = new Notices();
