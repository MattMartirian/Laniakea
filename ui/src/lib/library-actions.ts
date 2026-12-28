/**
 * Library changes started from menus and buttons: new folder, rename,
 * import, export, move and delete. They open the shared dialogs and refresh
 * the views; imports, exports, deletes and moves between zones run as background jobs.
 */
import { api } from './api';
import { ApiError, type FolderNode, type TransferCheck, type ImportMode, type Item, type MoveResult, type MoveSource, type ProtectRequest, type ZoneKind, type ZoneRef } from './api/types';
import { t } from './i18n/index.svelte';
import { hasNativeDialogs, pickFiles, pickFolder, pickFolders } from './native';
import { deletePolicy } from './state/deletepolicy.svelte';
import { dialogs, type VaultTarget } from './state/dialogs.svelte';
import { jobs } from './state/jobs.svelte';
import { library } from './state/library.svelte';
import { selection } from './state/selection.svelte';
import { settings } from './state/settings.svelte';
import { toasts } from './state/toasts.svelte';
import { guardOf, holdsProtected, vaultId, visibility } from './zones';

export const PUBLIC_ROOT = 'zone-public';

/** Message for an error the service answered with. */
export function errorText(error: unknown): string {
  const code = error instanceof ApiError ? error.code : 'unknown';
  const key = `error.${code}`;
  const text = t(key);
  return text === key ? t('error.generic', { code }) : text;
}

export function folderLabel(folder: FolderNode): string {
  if (folder.zoneRoot) return t(`zone.${folder.zone}`);
  // The only folder that comes without a name is a locked one that hides it.
  return folder.name || t('vault.unnamed');
}

/** A file's title. The only one without is a locked file that hides it. */
export function itemLabel(item: Item): string {
  return item.title || t('vault.file.unnamed');
}

/**
 * Moving and deleting work in Public and in any open zone. A folder with a password of its own needs no opening for it:
 * nothing inside is touched or shown.
 */
export function canChange(folder: FolderNode | null): boolean {
  return folder !== null && !folder.zoneRoot && (!folder.locked || folder.vault);
}

/** A hidden name can only be changed by who can see it. */
export function canRename(folder: FolderNode | null): boolean {
  return canChange(folder) && !(folder?.locked && folder.nameHidden);
}

/** What protects a file, when the view it is in does not say it already; null when there is nothing to tell. */
export function protectionBadge(item: Item): string | null {
  const here = library.current;
  if (!settings.showZoneBadge || guardOf(item) === 'public') return null;
  if (item.vault) return t(item.locked ? 'vault.file.unnamed' : 'vault.file.badge');
  if (item.zone !== 'public') return here?.zone === item.zone ? null : t(`zone.${item.zone}`);
  return here?.sealed ? null : t('vault.badge');
}

/** What a zone is called; a folder with a password of its own, by its name. */
export function zoneLabel(zone: ZoneRef): string {
  const id = vaultId(zone);
  if (id === null) return t(`zone.${zone}`);
  const folder = library.find(id);
  return folder ? folderLabel(folder) : t('vault.unnamed');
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
  if (!canRename(folder)) {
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

/**
 * Says what a move did. When files go to a more visible zone, their tags go with them and become visible
 * there, so the message says so and offers to take the move back (which also forgets the names it made).
 * What moved is no longer selected: it left the view, and between zones it even has a new id. With `told`, what the
 * jobs pop-up has said already is not repeated.
 */
function announceMove(result: MoveResult, asked: number, told = false): void {
  for (const item of result.items) selection.ids.delete(item.from);
  const moved = [...result.items, ...result.folders];
  const refused = !told && result.refused > 0 ? t('move.refused', { count: result.refused }) : '';
  if (moved.length === 0) {
    if (!told) toasts.show(refused || t('move.already', { count: asked }));
    return;
  }
  const say = (text: string) => (refused ? `${text} ${refused}` : text);
  const exposed = moved.filter((item) => visibility(item.toZone) > visibility(item.fromZone) && item.tags.length > 0);
  if (exposed.length === 0) {
    if (!told) toasts.show(say(t('move.done', { count: moved.length })));
    return;
  }
  const tags = [...new Set(exposed.flatMap((item) => item.tags))];
  const shown = tags.slice(0, 3).join(', ') + (tags.length > 3 ? '…' : '');
  const undo = async () => {
    try {
      const home = [...new Set(moved.map((m) => m.fromZone))].map(zoneLabel).join(', ');
      const from = moved.map((m) => m.fromZone).reduce((a, b) => (visibility(a) < visibility(b) ? a : b));
      const folder = library.find(vaultId(from) ?? '');
      const zone = vaultId(from) === null ? (from as ZoneKind) : folder ? guardOf(folder) : 'hidden';
      jobs.track(await api.undoMove(result), 'move', t('jobs.items', { count: moved.length }), { folderLabel: home, zone });
    } catch (err) {
      toasts.show(errorText(err));
    }
  };
  toasts.show(say(t('move.visible', { count: moved.length, zone: zoneLabel(exposed[0].toZone), tags: shown })), {
    label: t('move.undo'),
    run: undo,
  });
}

/** Starts a move. Inside a zone it is over at once; between zones the jobs pop-up follows it. */
export async function startMove(what: MoveSource, folder: FolderNode, name?: string, leaveOut = false): Promise<void> {
  const count = what.itemIds.length + what.folderIds.length;
  const started = await api.startMove(what, folder.id, leaveOut);
  if (started.id === null) {
    announceMove(started.result, count);
    await library.refresh();
    return;
  }
  const { id, zone } = started;
  const again = () => void startMove(what, folder, name, true).catch((err) => toasts.show(errorText(err)));
  jobs.track(id, 'move', name ?? t('jobs.items', { count }), {
    folderLabel: folderLabel(folder),
    zone,
    retry: leaveOut ? undefined : again,
    // The pop-up already says how it went; what it cannot say is what became visible.
    onDone: () => void api.moveResult(id).then((result) => announceMove(result, count, settings.showJobsPopup), () => {}),
  });
}

/** Checks a move and starts it, unless there is something to ask first. Then it answers with what that is. */
export async function checkedMove(what: MoveSource, folder: FolderNode, name?: string): Promise<TransferCheck | null> {
  const check = await api.checkMove(what, folder.id);
  if (needsReview(check)) return check;
  await startMove(what, folder, name);
  return null;
}

/** Moves items into a folder right away (dropped on it). */
export async function moveInto(ids: string[], folderId: string): Promise<void> {
  const folder = library.find(folderId);
  if (!folder) return;
  const what = { itemIds: ids, folderIds: [] };
  try {
    const check = await checkedMove(what, folder);
    if (check) dialogs.moving = { what, into: { folder, check } };
  } catch (err) {
    toasts.show(errorText(err));
  }
}

export function moveItems(ids: string[], name?: string): void {
  if (ids.length === 0) return;
  dialogs.moving = { what: { itemIds: ids, folderIds: [] }, name: ids.length === 1 ? name : undefined };
}

/** Moves a folder, with everything in it. */
export function moveFolder(folder: FolderNode): void {
  dialogs.moving = { what: { itemIds: [], folderIds: [folder.id] }, name: folderLabel(folder) };
}

/** Last part of a local path, for labels only. */
function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** An import or a move that takes more room than this says so before it starts. */
export const BIG_TRANSFER = 5_000_000_000;

/** Whether the user has something to decide, or to know, before an import or a move starts. */
export function needsReview(check: TransferCheck): boolean {
  return check.missing > 0 || check.blockedCount > 0 || check.needed > BIG_TRANSFER;
}

/** Starts a background import; the jobs pop-up and header icon follow it. */
export async function startImport(folder: FolderNode, paths: string[], mode: ImportMode, leaveOut = false): Promise<void> {
  if (paths.length === 0) return;
  const subject = paths.length === 1 ? baseName(paths[0]) : t('jobs.files', { count: paths.length });
  const id = await api.startImport(folder.id, paths, mode, leaveOut);
  const again = () => void startImport(folder, paths, mode, true).catch((err) => toasts.show(errorText(err)));
  jobs.track(id, 'import', subject, { folderLabel: folderLabel(folder), zone: guardOf(folder), retry: leaveOut ? undefined : again });
}

/** Whether the view can have protected files among the rest: at the root, or around a folder with its own password. */
export function mayListProtected(): boolean {
  return holdsProtected(library.current ? [library.current] : library.tree);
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
  // A selection can reach pages that are not loaded, and any of them may hold a protected file.
  const unsure = ids.length > 1 && mayListProtected();
  const path = await pickFolder(t(zone === 'public' && !unsure ? 'export.pick' : 'export.pickDecrypted'));
  if (path === null) return;
  const subject = ids.length === 1 && name ? name : t('jobs.items', { count: ids.length });
  try {
    jobs.track(await api.startExport(ids, path), 'export', subject, { folderLabel: baseName(path) || path, zone });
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
  if (!canChange(folder)) {
    toasts.show(t('folder.cannotDelete'));
    return;
  }
  const name = folderLabel(folder);
  confirmDelete(name, true, folder.zone, async () => {
    const id = await api.startDelete([], [folder.id]);
    jobs.track(id, 'delete', name);
  });
}

export function folderTarget(folder: FolderNode): VaultTarget {
  const { id, zone, sealed, nameHidden } = folder;
  return { id, file: false, name: folderLabel(folder), zone, sealed, nameHidden, tagsHidden: false };
}

export function fileTarget(item: Item): VaultTarget {
  const { id, zone, sealed, nameHidden = false, tagsHidden = false } = item;
  return { id, file: true, name: itemLabel(item), zone, sealed, nameHidden, tagsHidden };
}

/**
 * Gives a folder or a file a password of its own. False when the master password is wrong; otherwise the jobs pop-up
 * follows it. It may have another id when it ends, so whoever is in the folder is taken along.
 */
export async function protect(target: VaultTarget, request: Omit<ProtectRequest, 'id'>): Promise<boolean> {
  const id = await api.protect({ id: target.id, ...request });
  if (id === null) return false;
  trackProtection(id, 'protect', target);
  return true;
}

/** Takes the password of an open folder or file away. */
export async function unprotect(target: VaultTarget, leaveOut: boolean): Promise<void> {
  trackProtection(await api.unprotect(target.id, leaveOut), 'unprotect', target);
}

function trackProtection(id: string, kind: 'protect' | 'unprotect', target: VaultTarget): void {
  jobs.track(id, kind, target.name, {
    folderLabel: target.name,
    zone: guardOf({ zone: target.zone, sealed: true }),
    // Nothing keeps the passwords, so it is asked again from the start.
    retry: () => (dialogs.vault = { target, mode: kind === 'protect' ? 'set' : 'remove' }),
    onDone: (job) => {
      if (job.folderId) library.replaced(target.id, job.folderId);
    },
  });
}

/** The text for a folder, or for a file where that one says something else. */
export function vaultText(target: VaultTarget, key: string, vars: Record<string, string | number> = {}): string {
  return t(target.file ? `vault.file.${key}` : `vault.${key}`, vars);
}

/** Shows a file or a folder of Public in the File Explorer. */
export async function reveal(id: string, folder: boolean): Promise<void> {
  try {
    await api.reveal(id, folder);
  } catch (err) {
    toasts.show(errorText(err));
  }
}

/** Hides the name of what has a password while it is locked, or the tags of a file, or shows them again. */
export async function setHidden(target: VaultTarget, what: 'name' | 'tags', hidden: boolean): Promise<void> {
  try {
    await api.setHidden(target.id, { [what]: hidden });
    toasts.show(vaultText(target, `${what}${hidden ? 'Hidden' : 'Shown'}`));
    await library.refresh();
  } catch (err) {
    toasts.show(errorText(err));
  }
}
