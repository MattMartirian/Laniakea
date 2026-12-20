/**
 * Recently visited folders for the jump list. Kept in memory only: writing
 * folder ids to storage would leave traces of protected zones on disk.
 */
const MAX = 8;

class Recent {
  ids = $state<string[]>([]);

  visit(id: string): void {
    this.ids = [id, ...this.ids.filter((x) => x !== id)].slice(0, MAX);
  }
}

export const recent = new Recent();
