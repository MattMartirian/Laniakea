<script lang="ts">
  /**
   * Tag filters as chips under the search box. A search narrows the chips;
   * a click cycles a tag through included (green), excluded (red) and
   * unused. Tags in use come first. The chips fold away and page through
   * when there are many.
   */
  import Icon from './Icon.svelte';
  import { tint } from '../lib/color';
  import { api } from '../lib/api';
  import type { TagCount } from '../lib/api/types';
  import { formatCount } from '../lib/format';
  import { t } from '../lib/i18n/index.svelte';
  import { library } from '../lib/state/library.svelte';
  import { tags as tagState } from '../lib/state/tags.svelte';
  import { TextMeter, packPages } from '../lib/tag-pages';

  /** Without it the panel has no fold button: its layout shows or hides it. */
  let { foldable = true }: { foldable?: boolean } = $props();

  const ROWS = 3;
  /** The search box and its buttons, left of the first row. */
  const TOOLS_W = 290;
  /** The box at the end of every row that the chips never enter ("Quitar filtros" and the fold button on top, the page buttons below) is as wide as the first one's controls. */
  const SIDE_FALLBACK = 134;
  const ROW_GAP = 8;
  const PILL_EXTRA = 50;
  const FOLDED_KEY = 'laniakea.tagPanelFolded';

  let tags = $state<TagCount[]>([]);
  let needle = $state('');
  let page = $state(0);
  let storedFold = $state(localStorage.getItem(FOLDED_KEY) === '1');
  const folded = $derived(foldable && storedFold);

  // A locked zone's tags do not exist for the app: a filter on one drops by itself, and matches nothing.
  $effect(() => {
    void library.version;
    void tagState.refresh().then(() => {
      // A tag with no files left matches nothing: an "all of" filter on it would hide every file, so it drops too.
      const used = new Set(tagState.all.filter((x) => x.count > 0).map((x) => x.name));
      const known = new Set(tagState.all.map((x) => x.name));
      const stale = (f: (typeof library.tags)[number]) => !known.has(f.tag) || (!f.exclude && !used.has(f.tag));
      if (library.tags.some(stale)) library.tags = library.tags.filter((f) => !stale(f));
    });
  });

  // Tags of the current folder and its subfolders only (GDD 7.1).
  $effect(() => {
    const id = library.currentId;
    void library.version;
    api.listTags(id).then(
      (list) => (tags = [...list].sort((a, b) => b.count - a.count)),
      () => (tags = []),
    );
  });

  function stateOf(tag: string): 'off' | 'include' | 'exclude' | 'any' {
    const filter = library.tags.find((f) => f.tag === tag);
    return filter ? (filter.exclude ? 'exclude' : filter.any ? 'any' : 'include') : 'off';
  }

  const shown = $derived.by(() => {
    const q = needle.trim().toLowerCase().replace(/\s+/g, '_');
    // A filter that is on always has its chip, even when this folder holds no file with it, so it can be turned off.
    const absent = library.tags.filter((f) => !tags.some((x) => x.tag === f.tag)).map((f) => ({ tag: f.tag, count: 0 }));
    const list = [...tags, ...absent].filter((x) => q === '' || x.tag.includes(q));
    // Tags in use first, so they never hide on a later page.
    const used = (x: TagCount) => (library.tags.some((f) => f.tag === x.tag) ? 0 : 1);
    return [...list].sort((a, b) => used(a) - used(b));
  });
  let width = $state(0);
  let panel = $state<HTMLElement>();
  const meter = new TextMeter();
  $effect(() => {
    if (panel) meter.use(`13px ${getComputedStyle(panel).fontFamily}`);
  });
  const inner = $derived(Math.max(0, width - 22));
  let sideW = $state(0);
  const side = $derived(sideW || SIDE_FALLBACK);
  const caps = $derived([inner - TOOLS_W - side - 2 * ROW_GAP, inner - side - ROW_GAP, inner - side - ROW_GAP]);
  const paged = $derived(
    packPages(shown, (x) => meter.width(x.tag) + meter.width(formatCount(x.count)) * 0.85 + PILL_EXTRA, caps),
  );
  const pages = $derived(Math.max(1, paged.length));
  const rows = $derived(paged[Math.min(page, paged.length - 1)] ?? [[], [], []]);

  $effect(() => {
    if (page > pages - 1) page = pages - 1;
  });

  function setFolded(value: boolean): void {
    storedFold = value;
    localStorage.setItem(FOLDED_KEY, value ? '1' : '0');
  }
</script>

<section
  class="panel"
  aria-label={t('tags.label')}
  bind:this={panel}
  bind:clientWidth={width}
  style:--side-w="{side}px"
>
  <div class="row first">
    <div class="tools">
      <label class="search">
        <span class="visually-hidden">{t('tags.filter')}</span>
        <Icon name="tag" size={16} />
        <input
          type="search"
          autocomplete="off"
          spellcheck="false"
          placeholder={t('tags.filter')}
          bind:value={needle}
          oninput={() => {
            page = 0;
            if (folded) setFolded(false);
          }}
        />
      </label>
      <button
        class="btn icon ghost"
        type="button"
        aria-label={t('tags.manager.open')}
        title={t('tags.manager.open')}
        onclick={() => (tagState.managerOpen = true)}
      >
        <Icon name="edit" size={16} />
      </button>
    </div>
    {#if !folded}{@render pills(rows[0], rows[1].length > 0)}{/if}
    <div class="side first" bind:clientWidth={sideW}>
      <!-- Always there, so nothing moves when a filter is turned on or off. -->
      <button
        class="btn ghost clear"
        type="button"
        disabled={library.tags.length === 0}
        onclick={() => (library.tags = [])}
      >
        {t('tags.clear')}
      </button>
      {#if foldable}
        <button
          class={['btn icon ghost fold', { folded }]}
          type="button"
          aria-expanded={!folded}
          aria-controls="tag-chips"
          aria-label={t(folded ? 'tags.panel.expand' : 'tags.panel.collapse')}
          title={t(folded ? 'tags.panel.expand' : 'tags.panel.collapse')}
          onclick={() => setFolded(!folded)}
        >
          <Icon name="chevron" size={16} />
        </button>
      {/if}
    </div>
  </div>

  {#if !folded}
    <div id="tag-chips" class="more">
      {#if shown.length === 0}
        <p class="empty">{t('tags.none')}</p>
      {/if}
      {#if rows[1].length > 0}
        <div class="row">
          {@render pills(rows[1], rows[2].length > 0)}
          <div class="side"></div>
        </div>
      {/if}
      {#if rows[2].length > 0 || pages > 1}
        <div class="row last">
          {@render pills(rows[2], page < pages - 1)}
          <div class="side">
            {#if pages > 1}
              <nav class="pager" aria-label={t('tags.panel.pages')}>
                <button
                  class="btn icon ghost"
                  type="button"
                  aria-label={t('tags.panel.prev')}
                  disabled={page === 0}
                  onclick={() => page--}
                >
                  <Icon name="chevron" size={14} />
                </button>
                <span>{page + 1}/{pages}</span>
                <button
                  class="btn icon ghost next"
                  type="button"
                  aria-label={t('tags.panel.next')}
                  disabled={page >= pages - 1}
                  onclick={() => page++}
                >
                  <Icon name="chevron" size={14} />
                </button>
              </nav>
            {/if}
          </div>
        </div>
      {/if}
    </div>
  {/if}
</section>

{#snippet pills(list: TagCount[], spread: boolean)}
  <ul class={['pills', { spread }]} title={t('tags.help')}>
    {#each list as { tag, count } (tag)}
      {const state = $derived(stateOf(tag))}
      <li>
        <button
          type="button"
          class={['chip', state]}
          style={state === 'off' ? tint(tagState.colorOf(tag)) : undefined}
          aria-label={t(`tags.state.${state}`, { tag })}
          onclick={() => library.includeTag(tag)}
          oncontextmenu={(e) => {
            e.preventDefault();
            library.excludeTag(tag);
          }}
          onauxclick={(e) => {
            if (e.button === 1) {
              e.preventDefault();
              library.removeTag(tag);
            }
          }}
          onmousedown={(e) => {
            // No autoscroll cursor on a middle click.
            if (e.button === 1) e.preventDefault();
          }}
          onkeydown={(e) => {
            if (e.key === 'Delete' || e.key === 'Backspace') library.removeTag(tag);
            else if (e.key === '-') library.excludeTag(tag);
          }}
        >
          <span class="mark" aria-hidden="true">
            {#if state === 'include'}<Icon name="check" size={12} />{/if}
            {#if state === 'exclude'}<Icon name="close" size={12} />{/if}
            {#if state === 'any'}<span class="or">|</span>{/if}
          </span>
          <span class="name">{tag}</span>
          <span class="count">{formatCount(count)}</span>
        </button>
      </li>
    {/each}
  </ul>
{/snippet}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    background: var(--surface-1);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 32px;
  }
  .row.last {
    justify-content: space-between;
  }
  .more {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .tools {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    width: 290px;
  }
  /* The reserved box at the end of every row: the chips never reach into it. */
  .side {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: flex-end;
    gap: 4px;
    width: var(--side-w);
  }
  .side.first {
    width: max-content;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 1;
    min-width: 0;
    height: 32px;
    padding: 0 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius-s);
    color: var(--text-3);
    background: var(--bg);
  }
  .search:focus-within {
    border-color: var(--accent);
  }
  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    color: var(--text);
    font: inherit;
    font-size: 13px;
    outline: none;
  }
  .clear {
    flex: none;
    font-size: 13px;
    transition: opacity var(--m-micro) ease-out;
  }
  .clear:disabled {
    opacity: 0.35;
    cursor: default;
  }
  /* The chevron points down when open, sideways when folded. */
  .fold :global(svg) {
    rotate: 90deg;
    transition: rotate var(--m-micro) ease-out;
  }
  .fold.folded :global(svg) {
    rotate: 0deg;
  }
  .empty {
    margin: 0;
    font-size: 13px;
    color: var(--text-3);
  }
  .pills li {
    flex: none;
  }
  /* A full row stretches to both edges, so the rows end in a line instead of ragged. */
  .pills.spread {
    justify-content: space-between;
  }
  .pills {
    display: flex;
    flex: 1;
    min-width: 0;
    gap: 6px;
    overflow: hidden;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    height: 28px;
    padding: 0 10px 0 6px;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--surface-2);
    color: var(--text-2);
    font: inherit;
    font-size: 13px;
    cursor: pointer;
    transition:
      background var(--m-micro) ease-out,
      border-color var(--m-micro) ease-out;
  }
  .chip:hover {
    color: var(--text);
    border-color: var(--text-3);
  }
  .mark {
    display: grid;
    place-items: center;
    width: 16px;
    height: 16px;
    border: 1px solid var(--text-3);
    border-radius: 4px;
  }
  .include {
    color: var(--text);
    border-color: var(--success);
    background: color-mix(in srgb, var(--success) 16%, transparent);
  }
  .include .mark {
    border-color: var(--success);
    background: var(--success);
    color: var(--bg);
  }
  .any {
    color: var(--text);
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .any .mark {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--bg);
    font-size: 10px;
    font-weight: 700;
    line-height: 1;
  }
  .exclude {
    color: var(--text);
    border-color: var(--danger);
    background: color-mix(in srgb, var(--danger) 14%, transparent);
  }
  .exclude .mark {
    border-color: var(--danger);
    background: var(--danger);
    color: var(--bg);
  }
  .exclude .name {
    text-decoration: line-through;
  }
  .count {
    font-size: 11px;
    color: var(--text-3);
    font-variant-numeric: tabular-nums;
  }
  .pager {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 4px;
    font-size: 12px;
    color: var(--text-2);
    font-variant-numeric: tabular-nums;
  }
  .pager :global(svg) {
    rotate: 180deg;
  }
  .pager .next :global(svg) {
    rotate: 0deg;
  }
</style>
