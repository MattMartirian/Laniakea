<script lang="ts">
  /** The pages of a long list: first, previous, a page by number, next and last. */
  import Icon from './Icon.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import type { ListModel } from '../lib/list/model.svelte';

  let { list }: { list: ListModel } = $props();
</script>

<nav class="pager" aria-label={t('pager.label')}>
  <button class="btn icon ghost" type="button" title={t('pager.first')} aria-label={t('pager.first')} disabled={list.page === 0} onclick={() => void list.goToPage(0)}>
    <span class="flip"><Icon name="chevron" size={16} /></span><span class="flip second"><Icon name="chevron" size={16} /></span>
  </button>
  <button class="btn icon ghost" type="button" title={t('pager.prev')} aria-label={t('pager.prev')} disabled={list.page === 0} onclick={() => void list.goToPage(list.page - 1)}>
    <span class="flip"><Icon name="chevron" size={16} /></span>
  </button>
  <label class="where">
    <span class="visually-hidden">{t('pager.go')}</span>
    <input
      type="number"
      min="1"
      max={list.pages}
      value={list.page + 1}
      aria-label={t('pager.go')}
      onchange={(e) => {
        const n = e.currentTarget.valueAsNumber;
        void list.goToPage(Number.isFinite(n) ? n - 1 : list.page);
        e.currentTarget.value = String(Math.min(list.pages, Math.max(1, Number.isFinite(n) ? n : list.page + 1)));
      }}
    />
    <span aria-live="polite">{t('pager.page', { page: list.page + 1, pages: list.pages })}</span>
  </label>
  <button class="btn icon ghost" type="button" title={t('pager.next')} aria-label={t('pager.next')} disabled={list.page >= list.pages - 1} onclick={() => void list.goToPage(list.page + 1)}>
    <Icon name="chevron" size={16} />
  </button>
  <button class="btn icon ghost" type="button" title={t('pager.last')} aria-label={t('pager.last')} disabled={list.page >= list.pages - 1} onclick={() => void list.goToPage(list.pages - 1)}>
    <Icon name="chevron" size={16} /><Icon name="chevron" size={16} />
  </button>
  <span class="span">{t('pager.range', { from: list.base + 1, to: list.base + list.count, total: list.allEntries })}</span>
</nav>

<style>
  .pager {
    display: flex;
    align-items: center;
    justify-content: center;
    flex-wrap: wrap;
    gap: 4px;
    font-size: 13px;
    color: var(--text-2);
  }
  .pager .btn {
    display: inline-flex;
  }
  .flip {
    display: inline-flex;
    rotate: 180deg;
  }
  .flip.second {
    margin-left: -10px;
  }
  .where {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    margin: 0 6px;
  }
  .where input {
    width: 64px;
    padding: 4px 6px;
    color: var(--text);
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    font: inherit;
    font-variant-numeric: tabular-nums;
  }
  .span {
    margin-left: 10px;
    color: var(--text-3);
  }
</style>
