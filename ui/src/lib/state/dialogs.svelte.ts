/**
 * Dialogs opened by library actions (menus, buttons). Each one is mounted
 * once in App and shows itself while its request is set.
 */

export interface NameRequest {
  title: string;
  submitLabel: string;
  initial: string;
  /** Throws an ApiError when the name is refused; the dialog shows why. */
  submit: (name: string) => Promise<void>;
}

export interface ImportRequest {
  folderId: string;
  folderLabel: string;
  paths: string[];
}

export interface MoveRequest {
  ids: string[];
}

class Dialogs {
  name = $state.raw<NameRequest | null>(null);
  importing = $state.raw<ImportRequest | null>(null);
  moving = $state.raw<MoveRequest | null>(null);
}

export const dialogs = new Dialogs();
