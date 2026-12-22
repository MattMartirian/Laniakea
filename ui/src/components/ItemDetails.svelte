<script lang="ts">
  /** Metadata of one item and its tags; a tag click adds it as a filter. */
  import type { Item } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { formatDate, formatSize } from '../lib/format';
  import TagEditor from './TagEditor.svelte';

  let { item }: { item: Item } = $props();
</script>

<dl class="details">
  <dt>{t('detail.name')}</dt>
  <dd class="mono">{item.name}</dd>
  <dt>{t('detail.kind')}</dt>
  <dd>{t(`kind.${item.kind}`)}</dd>
  <dt>{t('detail.size')}</dt>
  <dd>{formatSize(item.size)}</dd>
  <dt>{t('detail.modified')}</dt>
  <dd>{formatDate(item.modified)}</dd>
  {#if item.kind === 'image' || item.kind === 'video'}
    <dt>{t('detail.dimensions')}</dt>
    <dd>{item.width} × {item.height}</dd>
  {/if}
  {#if item.source}
    <dt>{t('detail.source')}</dt>
    <dd>{item.source}</dd>
  {/if}
</dl>

<TagEditor id={item.id} current={item.tags} />

<style>
  .details {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 6px 12px;
    margin: 0;
    font-size: 13px;
  }
  dt {
    color: var(--text-3);
  }
  dd {
    margin: 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .mono {
    font-family: ui-monospace, monospace;
    font-size: 12px;
  }
</style>
