<script lang="ts">
  /** Sort order and view switcher, like the reference top bar. */
  import Icon from './Icon.svelte';
  import type { SortKey } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { SORT_KEYS, VIEW_MODES, view } from '../lib/state/view.svelte';
</script>

<div class="viewbar">
  <label class="sort">
    <Icon name="sort" size={16} />
    <span class="visually-hidden">{t('view.sort')}</span>
    <select value={view.sort} onchange={(e) => view.setSort(e.currentTarget.value as SortKey)}>
      {#each SORT_KEYS as key (key)}
        <option value={key}>{t(`view.sort.${key}`)}</option>
      {/each}
    </select>
  </label>

  <div class="modes" role="radiogroup" aria-label={t('view.mode')}>
    {#each VIEW_MODES as mode (mode)}
      <button
        type="button"
        role="radio"
        class={['mode', { on: view.mode === mode }]}
        aria-checked={view.mode === mode}
        title={t(`view.mode.${mode}`)}
        aria-label={t(`view.mode.${mode}`)}
        onclick={() => view.setMode(mode)}
      >
        <Icon name={mode} size={16} />
      </button>
    {/each}
  </div>
</div>

<style>
  .viewbar {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-left: auto;
  }
  .sort {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius-s);
    color: var(--text-2);
  }
  select {
    border: 0;
    background: none;
    outline: none;
  }
  select option {
    background: var(--surface-2);
  }
  .modes {
    display: inline-flex;
    align-items: center;
    height: 32px;
    padding: 2px;
    border: 1px solid var(--border);
    border-radius: var(--radius-s);
  }
  .mode {
    display: inline-flex;
    align-items: center;
    height: 26px;
    padding: 0 7px;
    border: 0;
    border-radius: 4px;
    background: none;
    color: var(--text-3);
    transition: background-color var(--m-micro) ease-out;
  }
  .mode:hover {
    color: var(--text);
  }
  .mode.on {
    background: var(--surface-3);
    color: var(--text);
  }
</style>
