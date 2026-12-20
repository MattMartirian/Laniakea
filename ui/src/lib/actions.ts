/** Item actions. The mock only reports what would happen. */
import type { ZoneKind } from './api/types';
import { t } from './i18n/index.svelte';
import { toasts } from './state/toasts.svelte';

export type ItemAction = 'open' | 'download' | 'tag' | 'move' | 'delete';

/** In protected zones a download is an export of a decrypted copy, so it says so. */
export function actionLabel(action: ItemAction, zone: ZoneKind): string {
  if (action === 'download' && zone !== 'public') return t('actions.export');
  return t(`actions.${action}`);
}

export function runAction(action: ItemAction, count: number, zone: ZoneKind): void {
  toasts.show(t('actions.mock', { action: actionLabel(action, zone), count }));
}
