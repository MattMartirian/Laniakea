/**
 * Library changes started from menus and buttons: new folder, rename,
 * import and move. They open the shared dialogs and refresh the views.
 */
import { api } from './api';
import { ApiError, type FolderNode } from './api/types';
import { t } from './i18n/index.svelte';
import { hasNativeDialogs, pickImages } from './native';
import { dialogs } from './state/dialogs.svelte';
import { library } from './state/library.svelte';
import { toasts } from './state/toasts.svelte';

export const PUBLIC_ROOT = 'zone-public';

/** Message for an error the service answered with. */
export function errorText(error: unknown): string {
  const code = error instanceof ApiError ? error.code : 'unknown';
  const key = `error.${code}`;
  const text = t(key);
  return text === key ? t('error.generic', { code }) : text;
}

export function folderLabel(folder: FolderNode): string {
  return folder.zoneRoot ? t(`zone.${folder.zone}`) : folder.name;
}

/** Only Public folders can change until encrypted zones exist. */
export function canChange(folder: FolderNode | null): boolean {
  return folder !== null && folder.zone === 'public' && !folder.locked;
}

/** Folder that background actions act on: the open one, or Public at the root. */
export function currentTarget(): FolderNode | null {
  return library.current ?? library.find(PUBLIC_ROOT);
}

export function newFolder(parent: FolderNode | null = currentTarget()): void {
  if (!parent || !canChange(parent)) {
    toasts.show(t('folder.publicOnly'));
    return;
  }
  dialogs.name = {
    title: t('folder.new.title'),
    submitLabel: t('folder.new.submit'),
    initial: '',
    submit: async (name) => {
      const id = await api.createFolder(parent.id, name);
      await library.refresh();
      library.navigate(id);
    },
  };
}

export function renameFolder(folder: FolderNode): void {
  if (folder.zoneRoot || !canChange(folder)) {
    toasts.show(t('folder.cannotRename'));
    return;
  }
  dialogs.name = {
    title: t('folder.rename.title'),
    submitLabel: t('folder.rename.submit'),
    initial: folder.name,
    submit: async (name) => {
      await api.renameFolder(folder.id, name);
      await library.refresh();
    },
  };
}

/** Picks image files with the native dialog, then asks copy or move. */
export async function importInto(folder: FolderNode | null = currentTarget()): Promise<void> {
  if (!folder || !canChange(folder)) {
    toasts.show(t('folder.publicOnly'));
    return;
  }
  if (!hasNativeDialogs()) {
    toasts.show(t('import.needsDesktop'));
    return;
  }
  const paths = await pickImages(t('import.pick'), t('import.filter'));
  if (paths.length === 0) return;
  dialogs.importing = { folderId: folder.id, folderLabel: folderLabel(folder), paths };
}

export function moveItems(ids: string[]): void {
  if (ids.length === 0) return;
  dialogs.moving = { ids };
}
