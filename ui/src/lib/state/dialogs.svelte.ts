/**
 * Dialogs opened by library actions (menus, buttons). Each one is mounted
 * once in App and shows itself while its request is set.
 */

import type { FolderNode, MoveSource, TransferCheck, ZoneKind } from '../api/types';

export interface NameRequest {
  title: string;
  submitLabel: string;
  initial: string;
  /** Field label, when it is not "Name". */
  label?: string;
  /** A line under the field. */
  hint?: string;
  /** An empty value is a valid answer (it clears the field). */
  allowEmpty?: boolean;
  /** Throws an ApiError when the name is refused; the dialog shows why. */
  submit: (name: string) => Promise<void>;
}

export interface ImportRequest {
  folderId: string;
  folderLabel: string;
  paths: string[];
  /** Set when the files were already checked and there is something to ask before starting. */
  check?: TransferCheck;
}

export interface MoveRequest {
  what: MoveSource;
  /** Name of the one thing that moves, when there is only one. */
  name?: string;
  /** Set when the destination was already picked (dropped on it) and there is something to ask before starting. */
  into?: { folder: FolderNode; check: TransferCheck };
}

export interface DeleteRequest {
  /** What goes to the trash, as the dialog names it. */
  subject: string;
  folder: boolean;
  confirm: () => void;
}

export interface DragOutRequest {
  count: number;
  confirm: () => void;
}

/** A folder or a file that has, or could have, a password of its own. */
export interface VaultTarget {
  id: string;
  file: boolean;
  /** As it is called on screen. */
  name: string;
  zone: ZoneKind;
  sealed: boolean;
  nameHidden: boolean;
  tagsHidden: boolean;
}

export interface VaultRequest {
  target: VaultTarget;
  /** Give it a password, change the one it has or take it away. */
  mode: 'set' | 'change' | 'remove';
}

class Dialogs {
  name = $state.raw<NameRequest | null>(null);
  importing = $state.raw<ImportRequest | null>(null);
  moving = $state.raw<MoveRequest | null>(null);
  deleting = $state.raw<DeleteRequest | null>(null);
  vault = $state.raw<VaultRequest | null>(null);
  draggingOut = $state.raw<DragOutRequest | null>(null);
  /** The trash screen is open. */
  trashOpen = $state(false);
}

export const dialogs = new Dialogs();
