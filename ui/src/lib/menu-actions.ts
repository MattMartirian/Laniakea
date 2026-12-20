/**
 * Every action the custom right-click menu can show, per target. Settings
 * decide which ones appear and in what order (see state/menus).
 */
import type { IconName } from '../components/Icon.svelte';
import type { ZoneKind } from './api/types';
import { t } from './i18n/index.svelte';
import { toasts } from './state/toasts.svelte';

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
  /** Present when the folder belongs to an unlocked protected zone. */
  lockZone?: () => void;
}

export interface MenuAction {
  id: string;
  icon: IconName;
  danger?: boolean;
  label: (ctx: MenuContext) => string;
  available?: (ctx: MenuContext) => boolean;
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
    plain('move', 'move'),
    plain('rename', 'edit'),
    plain('delete', 'trash', true),
  ],
  folder: [
    { ...plain('open', 'folder'), run: (ctx) => ctx.open?.() },
    plain('newFolder', 'plus'),
    plain('rename', 'edit'),
    {
      ...plain('lock', 'lock'),
      available: (ctx) => ctx.lockZone !== undefined,
      run: (ctx) => ctx.lockZone?.(),
    },
    plain('delete', 'trash', true),
  ],
  background: [
    plain('newFolder', 'plus'),
    plain('import', 'upload'),
    { ...plain('selectAll', 'select'), available: (ctx) => ctx.selectAll !== undefined, run: (ctx) => ctx.selectAll?.() },
    { ...plain('refresh', 'refresh'), run: (ctx) => ctx.refresh?.() },
  ],
};
