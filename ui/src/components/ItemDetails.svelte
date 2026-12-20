<script lang="ts">
  /** Metadata of one item and its tags; a tag click adds it as a filter. */
  import type { Item } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { formatDate, formatSize } from '../lib/format';
  import { library } from '../lib/state/library.svelte';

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

<h3 class="heading">{t('detail.tags')}</h3>
{#if item.tags.length === 0}
  <p class="empty">{t('detail.noTags')}</p>
{:else}
  <ul class="tags">
    {#each item.tags as tag (tag)}
      <li>
        <button
          type="button"
          class="tag"
          title={t('detail.filterBy', { tag })}
          onclick={() => library.addTag(tag)}
        >
          {tag}
        </button>
      </li>
    {/each}
  </ul>
{/if}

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
  .heading {
    margin: 16px 0 8px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-3);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .empty {
    margin: 0;
    font-size: 13px;
    color: var(--text-3);
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .tag {
    padding: 3px 9px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--surface-2);
    color: var(--text-2);
    font-size: 12px;
    cursor: pointer;
  }
  .tag:hover {
    border-color: var(--accent);
    color: var(--text);
  }
</style>
