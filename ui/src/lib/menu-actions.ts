/**
 * Every action the custom right-click menu can show, per target. Settings
 * decide which ones appear and in what order (see state/menus).
 */
import type { IconName } from '../components/Icon.svelte';
import type { FolderNode, ZoneKind } from './api/types';
import { t } from './i18n/index.svelte';
import {
  currentTarget,
  deleteFolder,
  deleteItems,
  importInto,
  moveItems,
  newFolder,
  editItemTitle,
  renameFolder,
} from './library-actions';
import { toasts } from './state/toasts.svelte';
import { view } from './state/view.svelte';

export type MenuTarget = 'item' | 'folder' | 'background';

/** What the menu was opened on; callbacks are provided by the caller. */
export interface MenuContext {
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
}

export interface MenuAction {
  id: string;
  icon: IconName;
  danger?: boolean;
  label: (ctx: MenuContext) => string;
  available?: (ctx: MenuContext) => boolean;
  /** Draws a check box, ticked or not. */
  checked?: (ctx: MenuContext) => boolean;
  run: (ctx: MenuContext) => void;
}

function notYet(id: string, count = 1): void {
  toasts.show(t('actions.mock', { action: t(`menu.action.${id}`), count }));
}

function plain(id: string, icon: IconName, danger = false): MenuAction {
  return {
    id,
    icon,
    danger,
    label: () => t(`menu.action.${id}`),
    run: (ctx) => notYet(id, ctx.count),
  };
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

export const MENU_ACTIONS: Record<MenuTarget, MenuAction[]> = {
  item: [
    { ...plain('open', 'image'), run: (ctx) => ctx.open?.() },
    { ...plain('select', 'select'), run: (ctx) => ctx.toggleSelect?.() },
    {
      ...plain('download', 'download'),
      // In protected zones a download is an export of a decrypted copy.
      label: (ctx) => t(ctx.zone === 'public' ? 'menu.action.download' : 'actions.export'),
    },
    plain('tag', 'tag'),
    { ...plain('move', 'move'), run: (ctx) => moveItems(ctx.itemIds?.() ?? []) },
    {
      ...plain('rename', 'edit'),
      label: () => t('menu.action.title'),
      available: (ctx) => ctx.zone === 'public' && ctx.itemId !== undefined,
      run: (ctx) => {
        if (ctx.itemId) editItemTitle(ctx.itemId, ctx.itemName ?? '', ctx.itemFile ?? '');
      },
    },
    { ...plain('delete', 'trash', true), run: (ctx) => deleteItems(ctx.itemIds?.() ?? [], ctx.itemName) },
  ],
  folder: [
    { ...plain('open', 'folder'), run: (ctx) => ctx.open?.() },
    { ...plain('newFolder', 'plus'), run: (ctx) => newFolder(ctx.folder ?? null) },
    {
      ...plain('rename', 'edit'),
      run: (ctx) => {
        if (ctx.folder) renameFolder(ctx.folder);
      },
    },
    ...viewToggles,
    {
      ...plain('lock', 'lock'),
      available: (ctx) => ctx.lockZone !== undefined,
      run: (ctx) => ctx.lockZone?.(),
    },
    {
      ...plain('delete', 'trash', true),
      run: (ctx) => {
        if (ctx.folder) deleteFolder(ctx.folder);
      },
    },
  ],
  background: [
    { ...plain('newFolder', 'plus'), run: (ctx) => newFolder(ctx.folder ?? currentTarget()) },
    { ...plain('import', 'upload'), run: (ctx) => void importInto(ctx.folder ?? currentTarget()) },
    ...viewToggles,
    { ...plain('selectAll', 'select'), available: (ctx) => ctx.selectAll !== undefined, run: (ctx) => ctx.selectAll?.() },
    { ...plain('refresh', 'refresh'), run: (ctx) => ctx.refresh?.() },
  ],
};
