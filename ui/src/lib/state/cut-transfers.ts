/**
 * Tells how the transfers that were cut (the app closed, the power went) ended. Asked when the app starts and when a
 * zone opens, since only then is it known what became of one that was going to that zone.
 */
import { api } from '../api';
import { t } from '../i18n/index.svelte';
import { notices } from './notices.svelte';

export async function tellCutTransfers(): Promise<void> {
  const cut = await api.takeCutTransfers().catch(() => []);
  for (const how of cut) notices.ask(t(`transfer.cut.${how}`), [{ label: t('common.ok'), run: () => {} }]);
}
