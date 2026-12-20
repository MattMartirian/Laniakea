<script lang="ts">
  /**
   * Every tag in the current folder and below, most used first. Each tag
   * cycles through include, exclude and off, so building a query is a few
   * clicks with no typing.
   */
  import Icon from '../../components/Icon.svelte';
  import { api } from '../../lib/api';
  import type { TagCount } from '../../lib/api/types';
  import { t } from '../../lib/i18n/index.svelte';
  import { formatCount } from '../../lib/format';
  import { library } from '../../lib/state/library.svelte';

  let tags = $state<TagCount[]>([]);
  let needle = $state('');

  $effect(() => {
    const id = library.currentId;
    void library.version;
    api.listTags(id).then(
      (list) => (tags = [...list].sort((a, b) => b.count - a.count)),
      () => (tags = []),
    );
  });

  const shown = $derived(
    tags.filter((x) => needle.trim() === '' || x.tag.includes(needle.trim().toLowerCase())),
  );

  function stateOf(tag: string): 'off' | 'include' | 'exclude' {
    const filter = library.tags.find((f) => f.tag === tag);
    return filter ? (filter.exclude ? 'exclude' : 'include') : 'off';
  }

  function cycle(tag: string): void {
    const state = stateOf(tag);
    if (state === 'off') library.addTag(tag);
    else if (state === 'include') {
      library.tags = library.tags.map((f) => (f.tag === tag ? { tag, exclude: true } : f));
    } else library.removeTag(tag);
  }
</script>

<section class="facets" aria-labelledby="facets-title">
  <h2 id="facets-title">{t('tags.all')}</h2>
  <label class="filter">
    <span class="visually-hidden">{t('tags.filter')}</span>
    <Icon name="search" size={14} />
    <input type="search" placeholder={t('tags.filter')} bind:value={needle} />
  </label>
  <p class="help" id="facets-help">{t('tags.help')}</p>
  {#if shown.length === 0}
    <p class="help">{t('tags.none')}</p>
  {:else}
    <ul aria-describedby="facets-help">
      {#each shown as { tag, count } (tag)}
        {const state = $derived(stateOf(tag))}
        <li>
          <button
            type="button"
            class={['tag', state]}
            aria-label={t(`tags.state.${state}`, { tag })}
            onclick={() => cycle(tag)}
          >
            <span class="mark" aria-hidden="true">
              {state === 'include' ? '+' : state === 'exclude' ? '−' : ''}
            </span>
            <span class="name">{tag}</span>
            <span class="count">{formatCount(count)}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .facets {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
  }
  h2 {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--text-3);
  }
  .filter {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius-s);
    color: var(--text-3);
  }
  .filter:focus-within {
    border-color: var(--accent);
  }
  .filter input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    color: var(--text);
    font: inherit;
    font-size: 13px;
    outline: none;
  }
  .help {
    margin: 0;
    font-size: 12px;
    color: var(--text-3);
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    overflow: auto;
    list-style: none;
  }
  .tag {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 30px;
    padding: 0 8px;
    border: 1px solid transparent;
    border-radius: var(--radius-s);
    background: none;
    color: var(--text-2);
    font: inherit;
    font-size: 13px;
    text-align: left;
    cursor: pointer;
  }
  .tag:hover {
    background: var(--surface-2);
    color: var(--text);
  }
  .mark {
    display: inline-flex;
    justify-content: center;
    align-items: center;
    width: 16px;
    height: 16px;
    border: 1px solid var(--border);
    border-radius: 4px;
    font-weight: 700;
    font-size: 12px;
  }
  .include {
    color: var(--text);
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .include .mark {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--accent-text);
  }
  .exclude {
    color: var(--text);
    background: color-mix(in srgb, var(--danger) 12%, transparent);
  }
  .exclude .name {
    text-decoration: line-through;
  }
  .exclude .mark {
    border-color: var(--danger);
    color: var(--danger);
  }
  .name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    font-size: 12px;
    color: var(--text-3);
    font-variant-numeric: tabular-nums;
  }
</style>
