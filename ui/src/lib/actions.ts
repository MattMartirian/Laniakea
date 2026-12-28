/** What the item actions are called. */
import type { ZoneKind } from './api/types';
import { t } from './i18n/index.svelte';

export type ItemAction = 'open' | 'download' | 'tag' | 'move' | 'delete';

/** In protected zones a download is an export of a decrypted copy, so it says so. */
export function actionLabel(action: ItemAction, zone: ZoneKind): string {
  if (action === 'download' && zone !== 'public') return t('actions.export');
  return t(`actions.${action}`);
}
