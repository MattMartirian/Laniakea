/**
 * Library changes started from menus and buttons: new folder, rename,
 * import, export, move and delete. They open the shared dialogs and refresh
 * the views; imports, exports and deletes run as background jobs.
 */
import { api } from './api';
import { ApiError, type FolderNode, type ImportCheck, type ImportMode, type MoveResult, type ZoneKind } from './api/types';
import { t } from './i18n/index.svelte';
import { hasNativeDialogs, pickFiles, pickFolder, pickFolders } from './native';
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
      await api.createFolder(parent.id, name);
      await library.refresh();
      // The user stays where they are; the new folder shows in the list and under its parent in the tree.
      library.toggleExpanded(parent.id, true);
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

/** Picks files, or whole folders, with the native dialog, then asks copy or move. */
export async function importInto(folder: FolderNode | null = currentTarget(), what: 'files' | 'folders' = 'files'): Promise<void> {
  if (!folder || !canAdd(folder)) {
    toasts.show(t('folder.publicOnly'));
    return;
  }
  if (!hasNativeDialogs()) {
    toasts.show(t('import.needsDesktop'));
    return;
  }
  const paths = what === 'files' ? await pickFiles(t('import.pick')) : await pickFolders(t('import.pickFolder'));
  if (paths.length === 0) return;
  dialogs.importing = { folderId: folder.id, folderLabel: folderLabel(folder), paths };
}

/** How visible a zone is: Hidden shows nowhere, Public shows everywhere. */
const VISIBILITY: Record<ZoneKind, number> = { hidden: 0, private: 1, public: 2 };

/**
 * Says what a move did. When files go to a more visible zone, their tags go with them and become visible
 * there, so the message says so and offers to take the move back (which also forgets the names it made).
 * What moved is no longer selected: it left the view, and between zones it even has a new id.
 */
export function announceMove(result: MoveResult, asked = 1): void {
  for (const item of result.items) selection.ids.delete(item.from);
  const refused = result.refused > 0 ? t('move.refused', { count: result.refused }) : '';
  if (result.moved === 0) {
    toasts.show(refused || t('move.already', { count: asked }));
    return;
  }
  const say = (text: string) => (refused ? `${text} ${refused}` : text);
  const exposed = result.items.filter((item) => VISIBILITY[item.toZone] > VISIBILITY[item.fromZone] && item.tags.length > 0);
  if (exposed.length === 0) {
    toasts.show(say(t('move.done', { count: result.moved })));
    return;
  }
  const tags = [...new Set(exposed.flatMap((item) => item.tags))];
  const shown = tags.slice(0, 3).join(', ') + (tags.length > 3 ? '…' : '');
  const undo = async () => {
    try {
      await api.undoMove(result.items);
      toasts.show(t('move.undone', { count: result.moved }));
      await library.refresh();
    } catch (err) {
      toasts.show(errorText(err));
    }
  };
  toasts.show(say(t('move.visible', { count: result.moved, zone: t(`zone.${exposed[0].toZone}`), tags: shown })), {
    label: t('move.undo'),
    run: undo,
  });
}

/** Moves items into a folder right away (dropped on it), with a note of the result. */
export async function moveInto(ids: string[], folderId: string): Promise<void> {
  try {
    announceMove(await api.moveItems(ids, folderId), ids.length);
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

/** An import that takes more room than this says so before it starts. */
export const BIG_IMPORT = 5_000_000_000;

/** Whether the user has something to decide, or to know, before an import starts. */
export function needsReview(check: ImportCheck): boolean {
  return check.missing > 0 || check.blockedCount > 0 || check.needed > BIG_IMPORT;
}

/** Starts a background import; the jobs pop-up and header icon follow it. */
export async function startImport(folder: FolderNode, paths: string[], mode: ImportMode, leaveOut = false): Promise<void> {
  if (paths.length === 0) return;
  const subject = paths.length === 1 ? baseName(paths[0]) : t('jobs.files', { count: paths.length });
  const id = await api.startImport(folder.id, paths, mode, leaveOut);
  const again = () => void startImport(folder, paths, mode, true).catch((err) => toasts.show(errorText(err)));
  jobs.track(id, 'import', subject, folderLabel(folder), folder.zone, leaveOut ? undefined : again);
}

/**
 * Writes copies of items to a folder the user picks. Copies of a protected zone are readable there by anyone, so
 * the window that asks for the folder says so. `name` labels a single item.
 */
export async function exportItems(ids: string[], zone: ZoneKind, name?: string): Promise<void> {
  if (ids.length === 0) return;
  if (!hasNativeDialogs()) {
    toasts.show(t('export.needsDesktop'));
    return;
  }
  // At the root a selection can reach pages that are not loaded, and any of them may hold a protected file.
  const unsure = ids.length > 1 && library.current === null && library.tree.some((f) => f.zone !== 'public' && !f.locked);
  const path = await pickFolder(t(zone === 'public' && !unsure ? 'export.pick' : 'export.pickDecrypted'));
  if (path === null) return;
  const subject = ids.length === 1 && name ? name : t('jobs.items', { count: ids.length });
  try {
    jobs.track(await api.startExport(ids, path), 'export', subject, baseName(path) || path, zone);
  } catch (err) {
    toasts.show(errorText(err));
  }
}

/** Files dragged out of the window: copies go to a folder the user picks, after a warning when they were protected. */
export function dragOut(ids: string[], zone: ZoneKind, name?: string): void {
  const go = (): void => void exportItems(ids, zone, name);
  if (zone !== 'public' && settings.warnOnDragOut && hasNativeDialogs()) dialogs.draggingOut = { count: ids.length, confirm: go };
  else go();
}

/** Files dropped on the window are copied into the open folder (or Public). */
export function importDropped(paths: string[]): void {
  const folder = currentTarget();
  if (!folder || !canAdd(folder)) {
    toasts.show(t('folder.publicOnly'));
    return;
  }
  const start = async (): Promise<void> => {
    const check = await api.checkImport(folder.id, paths, 'copy');
    if (needsReview(check)) dialogs.importing = { folderId: folder.id, folderLabel: folderLabel(folder), paths, check };
    else await startImport(folder, paths, 'copy');
  };
  start().catch((err) => toasts.show(errorText(err)));
}

/** Asks first unless the user turned that off, then runs `work`. A zone set to skip the trash never asks. */
function confirmDelete(subject: string, folder: boolean, zone: ZoneKind | null, work: () => Promise<void>): void {
  const run = () => void work().catch((err) => toasts.show(errorText(err)));
  // Choosing "delete for good" for a section is already the decision, so nothing more is asked there.
  if (deletePolicy.forever(zone)) run();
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
