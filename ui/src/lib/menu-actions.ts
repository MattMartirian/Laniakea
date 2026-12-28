/**
 * Every action the custom right-click menu can show, per target. Settings
 * decide which ones appear and in what order (see state/menus).
 */
import type { IconName } from '../components/Icon.svelte';
import type { FolderNode, Item, ZoneKind } from './api/types';
import { t } from './i18n/index.svelte';
import {
  currentTarget,
  deleteFolder,
  deleteItems,
  importInto,
  canChange,
  canRename,
  moveFolder,
  moveItems,
  newFolder,
  editItemTitle,
  exportItems,
  renameFolder,
  reveal,
  fileTarget,
  folderTarget,
  setHidden,
} from './library-actions';
import { dialogs, type VaultRequest, type VaultTarget } from './state/dialogs.svelte';
import { hasNativeDialogs } from './native';
import { library } from './state/library.svelte';
import { tags } from './state/tags.svelte';
import { view } from './state/view.svelte';
import { guardOf } from './zones';

export type MenuTarget = 'item' | 'folder' | 'background';

/** What the menu was opened on; callbacks are provided by the caller. */
export interface MenuContext {
  /** Whose rules apply (see `guardOf`). */
  zone: ZoneKind;
  /** Items the action applies to (the selection, or the clicked item). */
  count?: number;
  open?: () => void;
  toggleSelect?: () => void;
  selectAll?: () => void;
  refresh?: () => void;
  /** Whose view the toggles change, when it is not `folder` (the root has no folder). */
  viewId?: string;
  /** Present when the folder belongs to an unlocked protected zone. */
  lockZone?: () => void;
  /** Folder the menu is about: the clicked one, or the open one for the background. */
  folder?: FolderNode | null;
  /** Ids of the items an item action applies to. */
  itemIds?: () => string[];
  /** Title of the item when the action applies to one item only. */
  itemName?: string;
  /** The item's file name, for the title dialog. */
  itemFile?: string;
  /** Its id when exactly one item is meant. */
  itemId?: string;
  /** That item, once it is loaded. */
  item?: Item;
  /** The ways to pick items in bulk, for the selection submenu. */
  selection?: SelectionTools;
}

/** The menu of a folder, wherever it is shown. */
export function folderMenu(folder: FolderNode, open: () => void): MenuContext {
  const protectedOpen = folder.zone !== 'public' && !folder.locked;
  return { zone: guardOf(folder), folder, open, lockZone: protectedOpen ? () => library.lockZone(folder.zone) : undefined };
}

/** One group of items the selection menu can pick or drop: `on` is whether they are all picked already. */
export interface SelectionTarget {
  on: boolean;
  run: () => void;
}

export interface SelectionTools {
  /** The item the menu was opened on; none from the empty background. */
  subject?: SelectionTarget;
  visible: SelectionTarget;
  page: SelectionTarget;
  folder: SelectionTarget;
}

export interface MenuAction {
  id: string;
  icon: IconName;
  danger?: boolean;
  label: (ctx: MenuContext) => string;
  available?: (ctx: MenuContext) => boolean;
  /** Draws a check box, ticked or not. */
  checked?: (ctx: MenuContext) => boolean;
  /** Opens a second list at the side instead of running. */
  submenu?: (ctx: MenuContext) => MenuAction[];
  run: (ctx: MenuContext) => void;
}

function plain(id: string, icon: IconName, danger = false): Omit<MenuAction, 'run'> {
  return { id, icon, danger, label: () => t(`menu.action.${id}`) };
}

/** The folder whose view the toggles change; the root counts as one. */
function viewOf(ctx: MenuContext): string | undefined {
  return ctx.viewId ?? ctx.folder?.id;
}

function viewable(ctx: MenuContext): boolean {
  return viewOf(ctx) !== undefined && !ctx.folder?.locked;
}

/** Quick toggles for how a folder is shown; the sort menu has the same. */
const viewToggles: MenuAction[] = [
  {
    ...plain('showFolders', 'folder'),
    available: (ctx) => viewable(ctx),
    checked: (ctx) => view.showsFolders(viewOf(ctx) ?? ''),
    run: (ctx) => view.toggleFor(viewOf(ctx) ?? '', 'folders'),
  },
  {
    ...plain('showSubitems', 'image'),
    available: (ctx) => viewable(ctx),
    checked: (ctx) => view.showsSubitems(viewOf(ctx) ?? ''),
    run: (ctx) => view.toggleFor(viewOf(ctx) ?? '', 'subitems'),
  },
];

/** What each way of picking is called, depending on whether it would pick or drop. */
function pick(id: 'subject' | 'visible' | 'page' | 'folder'): MenuAction {
  const key = id === 'subject' ? 'this' : id;
  return {
    id: `select-${id}`,
    icon: 'select',
    label: (ctx) => t(ctx.selection?.[id]?.on ? `selection.${key}.off` : `selection.${key}`),
    available: (ctx) => ctx.selection?.[id] !== undefined,
    run: (ctx) => ctx.selection?.[id]?.run(),
  };
}

/** "Selection": a list of ways to pick items, each also taking them back when they are all picked already. */
function selectionMenu(): MenuAction {
  return {
    ...plain('select', 'select'),
    submenu: () => [pick('subject'), pick('visible'), pick('page'), pick('folder')],
    run: () => undefined,
  };
}

/** What has, or could get, a password of its own: the one item meant, or the folder. */
function vaultOf(ctx: MenuContext): VaultTarget | null {
  if (ctx.item) return fileTarget(ctx.item);
  return ctx.folder ? folderTarget(ctx.folder) : null;
}

function askPassword(ctx: MenuContext, mode: VaultRequest['mode']): void {
  const target = vaultOf(ctx);
  if (target) dialogs.vault = { target, mode };
}

function isOpenVault(ctx: MenuContext): boolean {
  const what = ctx.item ?? ctx.folder;
  return what?.vault === true && !what.locked;
}

/** Hides one of the things that can be told while it is locked, or shows it again. */
function hider(what: 'name' | 'tags', hide: string, show: string): Omit<MenuAction, 'id' | 'icon'> {
  const hidden = (target: VaultTarget | null): boolean => (what === 'name' ? target?.nameHidden : target?.tagsHidden) ?? false;
  return {
    label: (ctx) => t(`menu.action.${hidden(vaultOf(ctx)) ? show : hide}${ctx.item ? '.file' : ''}`),
    run: (ctx) => {
      const target = vaultOf(ctx);
      if (target) void setHidden(target, what, !hidden(target));
    },
  };
}

/** Public is made of real files, so any of them can be seen in the File Explorer. */
function revealFolder(ctx: MenuContext): FolderNode | null {
  const folder = ctx.folder;
  return hasNativeDialogs() && folder && guardOf(folder) === 'public' && !folder.vault ? folder : null;
}

const revealAction: MenuAction = {
  ...plain('reveal', 'folder'),
  available: (ctx) => revealFolder(ctx) !== null,
  run: (ctx) => {
    const folder = revealFolder(ctx);
    if (folder) void reveal(folder.id, true);
  },
};

/** What can be done with the password a folder or a file has. */
const vaultMenu: MenuAction[] = [
  { ...plain('changePassword', 'edit'), run: (ctx) => askPassword(ctx, 'change') },
  { id: 'hideName', icon: 'hidden', ...hider('name', 'hideName', 'showName') },
  { id: 'hideTags', icon: 'tag', available: (ctx) => ctx.item !== undefined, ...hider('tags', 'hideTags', 'showTags') },
  { ...plain('removePassword', 'unlock'), run: (ctx) => askPassword(ctx, 'remove') },
];

/** Lock it, give it a password, or change the one it has: the same for a folder and for a file. */
function passwordActions(lock: 'lockFolder' | 'lockFile', canGet: (ctx: MenuContext) => boolean): MenuAction[] {
  return [
    {
      ...plain(lock, 'lock'),
      available: isOpenVault,
      run: (ctx) => {
        const target = vaultOf(ctx);
        if (target) void library.lockVault(target.id);
      },
    },
    { ...plain('setPassword', 'lock'), available: canGet, run: (ctx) => askPassword(ctx, 'set') },
    { ...plain('password', 'lock'), available: isOpenVault, submenu: () => vaultMenu, run: () => undefined },
  ];
}

export const MENU_ACTIONS: Record<MenuTarget, MenuAction[]> = {
  item: [
    { ...plain('open', 'image'), run: (ctx) => ctx.open?.() },
    { ...selectionMenu(), available: (ctx) => ctx.selection !== undefined },
    {
      ...plain('download', 'download'),
      // In protected zones a download is an export of a decrypted copy.
      label: (ctx) => t(ctx.zone === 'public' ? 'menu.action.download' : 'actions.export'),
      available: (ctx) => !ctx.item?.locked,
      run: (ctx) => void exportItems(ctx.itemIds?.() ?? [], ctx.zone, ctx.itemName),
    },
    {
      ...plain('reveal', 'folder'),
      available: ({ item }) => hasNativeDialogs() && !!item && guardOf(item) === 'public' && !item.vault && !item.missing,
      run: (ctx) => {
        if (ctx.itemId) void reveal(ctx.itemId, false);
      },
    },
    { ...plain('tag', 'tag'), available: (ctx) => !ctx.item?.locked, run: (ctx) => (tags.editing = ctx.itemIds?.() ?? null) },
    { ...plain('move', 'move'), run: (ctx) => moveItems(ctx.itemIds?.() ?? [], ctx.itemName) },
    {
      ...plain('rename', 'edit'),
      label: () => t('menu.action.title'),
      available: (ctx) => ctx.itemId !== undefined && !ctx.item?.locked,
      run: (ctx) => {
        if (ctx.itemId) editItemTitle(ctx.itemId, ctx.itemName ?? '', ctx.itemFile ?? '');
      },
    },
    ...passwordActions('lockFile', ({ item }) => !!item && !item.vault && !item.missing),
    { ...plain('delete', 'trash', true), run: (ctx) => deleteItems(ctx.itemIds?.() ?? [], ctx.itemName) },
  ],
  folder: [
    { ...plain('open', 'folder'), run: (ctx) => ctx.open?.() },
    revealAction,
    { ...plain('newFolder', 'plus'), available: (ctx) => !ctx.folder?.locked, run: (ctx) => newFolder(ctx.folder ?? null) },
    {
      ...plain('rename', 'edit'),
      available: (ctx) => canRename(ctx.folder ?? null),
      run: (ctx) => {
        if (ctx.folder) renameFolder(ctx.folder);
      },
    },
    {
      ...plain('move', 'move'),
      available: (ctx) => canChange(ctx.folder ?? null),
      run: (ctx) => {
        if (ctx.folder) moveFolder(ctx.folder);
      },
    },
    ...viewToggles,
    {
      ...plain('lock', 'lock'),
      available: (ctx) => ctx.lockZone !== undefined,
      run: (ctx) => ctx.lockZone?.(),
    },
    ...passwordActions('lockFolder', ({ folder }) => !!folder && !folder.zoneRoot && !folder.vault && !folder.locked),
    {
      ...plain('delete', 'trash', true),
      available: (ctx) => canChange(ctx.folder ?? null),
      run: (ctx) => {
        if (ctx.folder) deleteFolder(ctx.folder);
      },
    },
  ],
  background: [
    { ...plain('newFolder', 'plus'), run: (ctx) => newFolder(ctx.folder ?? currentTarget()) },
    { ...plain('import', 'upload'), run: (ctx) => void importInto(ctx.folder ?? currentTarget()) },
    { ...plain('importFolder', 'folder'), run: (ctx) => void importInto(ctx.folder ?? currentTarget(), 'folders') },
    revealAction,
    ...viewToggles,
    { ...selectionMenu(), available: (ctx) => ctx.selection !== undefined },
    { ...plain('selectAll', 'select'), available: (ctx) => ctx.selectAll !== undefined, run: (ctx) => ctx.selectAll?.() },
    { ...plain('refresh', 'refresh'), run: (ctx) => ctx.refresh?.() },
  ],
};
