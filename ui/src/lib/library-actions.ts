/**
 * Library changes started from menus and buttons: new folder, rename,
 * import, move and delete. They open the shared dialogs and refresh the
 * views; imports and deletes run as background jobs.
 */
import { api } from './api';
import { ApiError, type FolderNode, type ImportMode, type ZoneKind } from './api/types';
import { t } from './i18n/index.svelte';
import { hasNativeDialogs, pickImages } from './native';
import { deletePolicy } from './state/deletepolicy.svelte';
import { dialogs } from './state/dialogs.svelte';
import { jobs } from './state/jobs.svelte';
import { library } from './state/library.svelte';
import { selection } from './state/selection.svelte';
import { settings } from './state/settings.svelte';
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

/** Renaming and deleting work in Public and in any open zone. */
export function canChange(folder: FolderNode | null): boolean {
  return folder !== null && !folder.locked;
}

/** New folders and imports work in Public and in any zone that is open. */
export function canAdd(folder: FolderNode | null): boolean {
  return folder !== null && !folder.locked;
}

/** Folder that background actions act on: the open one, or Public at the root. */
export function currentTarget(): FolderNode | null {
  return library.current ?? library.find(PUBLIC_ROOT);
}

export function newFolder(parent: FolderNode | null = currentTarget()): void {
  if (!parent || !canAdd(parent)) {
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

/** Asks for the title shown for a file; empty goes back to its file name. */
export function editItemTitle(id: string, title: string, fileName: string): void {
  dialogs.name = {
    title: t('item.title.title'),
    submitLabel: t('item.title.submit'),
    label: t('item.title.label'),
    hint: t('item.title.hint', { file: fileName }),
    allowEmpty: true,
    initial: title,
    submit: async (value) => {
      await api.setItemTitle(id, value);
      await library.refresh();
    },
  };
}

/** Picks image files with the native dialog, then asks copy or move. */
export async function importInto(folder: FolderNode | null = currentTarget()): Promise<void> {
  if (!folder || !canAdd(folder)) {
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

/** Moves items into a folder right away (dropped on it), with a note of the result. */
export async function moveInto(ids: string[], folderId: string): Promise<void> {
  try {
    const moved = await api.moveItems(ids, folderId);
    toasts.show(t('move.done', { count: moved }));
    await library.refresh();
  } catch (err) {
    toasts.show(errorText(err));
  }
}

export function moveItems(ids: string[]): void {
  if (ids.length === 0) return;
  dialogs.moving = { ids };
}

/** Last part of a local path, for labels only. */
function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** Starts a background import; the jobs pop-up and header icon follow it. */
export async function startImport(folder: FolderNode, paths: string[], mode: ImportMode): Promise<void> {
  if (paths.length === 0) return;
  const subject = paths.length === 1 ? baseName(paths[0]) : t('jobs.files', { count: paths.length });
  const id = await api.startImport(folder.id, paths, mode);
  jobs.track(id, 'import', subject, folderLabel(folder), folder.zone);
}

/** Files dropped on the window are copied into the open folder (or Public). */
export function importDropped(paths: string[]): void {
  const folder = currentTarget();
  if (!folder || !canAdd(folder)) {
    toasts.show(t('folder.publicOnly'));
    return;
  }
  startImport(folder, paths, 'copy').catch((err) => toasts.show(errorText(err)));
}

/** Asks first unless the user turned that off, then runs `work`. */
function confirmDelete(subject: string, folder: boolean, zone: ZoneKind | null, work: () => Promise<void>): void {
  const run = () => void work().catch((err) => toasts.show(errorText(err)));
  // A final delete is always confirmed, whatever the setting for the trash says.
  if (deletePolicy.forever(zone)) dialogs.deleting = { subject, folder, forever: zone ? 'yes' : 'mixed', confirm: run };
  else if (settings.askBeforeDelete) dialogs.deleting = { subject, folder, confirm: run };
  else run();
}

/** Sends items to the app trash. `name` labels a single item. */
export function deleteItems(ids: string[], name?: string): void {
  if (ids.length === 0) return;
  const subject = ids.length === 1 && name ? name : t('jobs.items', { count: ids.length });
  confirmDelete(subject, false, library.current?.zone ?? null, async () => {
    const id = await api.startDelete(ids, []);
    for (const item of ids) selection.ids.delete(item);
    jobs.track(id, 'delete', subject);
  });
}

/** Sends a folder, with everything in it, to the app trash. */
export function deleteFolder(folder: FolderNode): void {
  if (folder.zoneRoot || !canChange(folder)) {
    toasts.show(t('folder.cannotDelete'));
    return;
  }
  confirmDelete(folder.name, true, folder.zone, async () => {
    const id = await api.startDelete([], [folder.id]);
    jobs.track(id, 'delete', folder.name);
  });
}
