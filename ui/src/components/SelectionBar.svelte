<script lang="ts">
  import Icon, { type IconName } from './Icon.svelte';
  import type { ZoneKind } from '../lib/api/types';
  import { actionLabel, type ItemAction } from '../lib/actions';
  import { exportItems, moveItems } from '../lib/library-actions';
  import { t } from '../lib/i18n/index.svelte';
  import { selection } from '../lib/state/selection.svelte';
  import { tags } from '../lib/state/tags.svelte';
  import { mCollapse } from '../lib/motion/transitions';

  let { zone, onDelete }: { zone: ZoneKind; onDelete: () => void } = $props();

  const ACTIONS: { action: ItemAction; icon: IconName }[] = [
    { action: 'tag', icon: 'tag' },
    { action: 'move', icon: 'move' },
    { action: 'download', icon: 'download' },
    { action: 'delete', icon: 'trash' },
  ];

  function run(action: ItemAction): void {
    if (action === 'tag') tags.editing = [...selection.ids];
    else if (action === 'move') moveItems([...selection.ids]);
    else if (action === 'delete') onDelete();
    else if (action === 'download') void exportItems([...selection.ids], zone);
  }
</script>

{#if selection.size > 0}
  <div class="bar" role="toolbar" aria-label={t('selection.toolbar')} transition:mCollapse={{ gap: true }}>
    <span class="count" role="status">{t('selection.count', { count: selection.size })}</span>
    {#each ACTIONS as { action, icon } (action)}
      <button
        class={['btn', { danger: action === 'delete' }]}
        type="button"
        onclick={() => run(action)}
      >
        <Icon name={icon} size={16} />
        {actionLabel(action, zone)}
      </button>
    {/each}
    <button
      class="btn icon ghost"
      type="button"
      title={t('selection.clear')}
      aria-label={t('selection.clear')}
      aria-keyshortcuts="Escape"
      onclick={() => selection.clear()}
    >
      <Icon name="close" size={16} />
    </button>
  </div>
{/if}

<style>
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    background: color-mix(in srgb, var(--accent) 12%, var(--surface-1));
    border: 1px solid color-mix(in srgb, var(--accent) 40%, transparent);
    border-radius: var(--radius-m);
  }
  .count {
    margin-right: auto;
    font-weight: 600;
  }
  .danger {
    color: var(--danger);
  }
</style>
