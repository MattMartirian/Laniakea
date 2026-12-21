<script lang="ts">
  /**
   * Tags first: the library is browsed by what things are, not where they
   * sit. Tags and saved searches fill the left column; the folder is just a
   * scope picker; a plain sentence says what the query means.
   */
  import { saved } from './saved.svelte';
  import ScopePicker from './ScopePicker.svelte';
  import TagFacets from './TagFacets.svelte';
  import Icon from '../../components/Icon.svelte';
  import JobsIndicator from '../../components/JobsIndicator.svelte';
  import ItemList from '../../components/ItemList.svelte';
  import Logo from '../../components/Logo.svelte';
  import SearchBox from '../../components/SearchBox.svelte';
  import ViewBar from '../../components/ViewBar.svelte';
  import type { FolderNode } from '../../lib/api/types';
  import { t } from '../../lib/i18n/index.svelte';
  import { library } from '../../lib/state/library.svelte';
  import { listing } from '../../lib/state/listing.svelte';
  import type { LayoutProps } from '../types';

  let { onOpenSettings, onRevealHidden, onUnlockAll }: LayoutProps = $props();

  let facetsOpen = $state(false);

  function label(node: FolderNode): string {
    return node.zoneRoot ? t(`zone.${node.zone}`) : node.name;
  }

  const zone = $derived(library.current?.zone ?? 'public');
  const canLockZone = $derived(zone !== 'public' && !library.current?.locked);

  function joined(list: string[], word: string): string {
    if (list.length <= 1) return list.join('');
    return `${list.slice(0, -1).join(', ')} ${t(word)} ${list.at(-1)}`;
  }

  /** Reads the query back in words, e.g. "140 items in Illustration, with ink and not sketch". */
  const sentence = $derived.by(() => {
    const folder = library.current ? label(library.current) : t('zone.root');
    const parts = [t('tags.sentence', { count: listing.total, folder })];
    const inc = library.tags.filter((f) => !f.exclude).map((f) => f.tag);
    const exc = library.tags.filter((f) => f.exclude).map((f) => f.tag);
    if (inc.length) parts.push(t('tags.with', { tags: joined(inc, 'tags.and') }));
    if (exc.length) parts.push(t('tags.without', { tags: joined(exc, 'tags.or') }));
    if (library.text.trim()) parts.push(t('tags.matching', { text: library.text.trim() }));
    return parts.join(', ');
  });
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape' && facetsOpen) facetsOpen = false;
  }}
/>

<div class="tagsl">
  <aside class={['left', { open: facetsOpen }]}>
    <div class="brand">
      <Logo size={22} />
      <span>Laniakea</span>
    </div>

    <section class="saved" aria-labelledby="saved-title">
      <h2 id="saved-title">{t('tags.saved')}</h2>
      {#if saved.list.length === 0}
        <p class="help">{t('tags.savedEmpty')}</p>
      {:else}
        <ul>
          {#each saved.list as search (search.id)}
            <li class="saved-row">
              <button type="button" class="apply" onclick={() => saved.apply(search)}>
                <Icon name="search" size={14} />
                <span>{search.name}</span>
              </button>
              <button
                type="button"
                class="btn icon ghost remove"
                aria-label={t('tags.removeSaved', { name: search.name })}
                onclick={() => saved.remove(search.id)}
              >
                <Icon name="close" size={14} />
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    <div class="facets"><TagFacets /></div>

    <button class="unlock" type="button" onclick={onUnlockAll}>
      <Icon name="key" size={16} />
      {t('master.unlockAll')}
    </button>
  </aside>
  {#if facetsOpen}
    <div class="scrim" role="presentation" onclick={() => (facetsOpen = false)}></div>
  {/if}

  <main id="main" class="main">
    <header class="top">
      <button
        class="btn icon ghost menu"
        type="button"
        aria-label={t('tags.all')}
        onclick={() => (facetsOpen = !facetsOpen)}
      >
        <Icon name="tag" />
      </button>
      <ScopePicker {onRevealHidden} {onUnlockAll} />
      <div class="spacer"></div>
      {#if canLockZone}
        <button class="btn ghost" type="button" onclick={() => library.lockZone(zone)}>
          <Icon name="lock" size={16} />
          {t('header.lockZone', { zone: t(`zone.${zone}`) })}
        </button>
      {/if}
      <button
        class="btn icon ghost"
        type="button"
        title={t('header.lockAll.hint')}
        aria-label={t('header.lockAll')}
        aria-keyshortcuts="Control+Shift+L"
        onclick={() => library.lockAll()}
      >
        <Icon name="shield" />
      </button>
      <JobsIndicator ghost />
      <button class="btn icon ghost" type="button" aria-label={t('settings.open')} onclick={onOpenSettings}>
        <Icon name="gear" />
      </button>
    </header>

    <div class="query"><SearchBox /></div>

    <div class="summary">
      {#if !library.current?.locked}
        <h1 class="sentence" role="status">{listing.ready ? sentence : ''}</h1>
        {#if library.filtering}
          <button class="btn" type="button" onclick={() => saved.saveCurrent()}>
            <Icon name="plus" size={16} />
            {t('tags.save')}
          </button>
          <button
            class="btn ghost"
            type="button"
            onclick={() => {
              library.tags = [];
              library.text = '';
            }}
          >
            {t('tags.clear')}
          </button>
        {/if}
      {/if}
      <div class="spacer"></div>
      <ViewBar />
    </div>

    <div class="list"><ItemList showSummary={false} showFolders={false} /></div>
  </main>
</div>

<style>
  .tagsl {
    display: grid;
    grid-template-columns: 280px minmax(0, 1fr);
    height: 100%;
  }
  .left {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-height: 0;
    padding: 0 12px;
    background: var(--surface-1);
    border-right: 1px solid var(--border);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 52px;
    font-weight: 600;
  }
  h2 {
    margin: 0 0 6px;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--text-3);
  }
  .help {
    margin: 0;
    font-size: 12px;
    color: var(--text-3);
  }
  .saved ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .saved-row {
    display: flex;
    align-items: center;
  }
  .apply {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 1;
    min-width: 0;
    height: 30px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius-s);
    background: none;
    color: var(--text-2);
    font: inherit;
    font-size: 13px;
    text-align: left;
    cursor: pointer;
  }
  .apply span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .apply:hover {
    background: var(--surface-2);
    color: var(--text);
  }
  .remove {
    width: 26px;
    height: 26px;
  }
  .facets {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
  }
  .facets > :global(*) {
    flex: 1;
  }
  .unlock {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 -12px;
    padding: 10px 14px;
    border: 0;
    border-top: 1px solid var(--border);
    background: none;
    color: var(--text-2);
    font: inherit;
    cursor: pointer;
  }
  .unlock:hover {
    color: var(--text);
    background: var(--surface-2);
  }
  .main {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
    min-height: 0;
    padding: 0 24px 16px;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 52px;
  }
  .spacer {
    flex: 1;
  }
  .menu {
    display: none;
  }
  .query :global(.search) {
    height: 48px;
    font-size: 16px;
    border-radius: var(--radius-l);
  }
  .summary {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .sentence {
    margin: 0;
    font-size: 18px;
    font-weight: 600;
  }
  .list {
    flex: 1;
    min-height: 0;
  }
  .scrim {
    display: none;
  }
  @media (max-width: 860px) {
    .tagsl {
      grid-template-columns: minmax(0, 1fr);
    }
    .left {
      position: fixed;
      inset: 0 auto 0 0;
      z-index: 40;
      width: 290px;
      transform: translateX(-100%);
      visibility: hidden;
      transition:
        transform var(--m-view) ease-out,
        visibility var(--m-view);
    }
    .left.open {
      transform: none;
      visibility: visible;
    }
    .scrim {
      display: block;
      position: fixed;
      inset: 0;
      z-index: 39;
      background: rgb(0 0 0 / 0.5);
    }
    .menu {
      display: inline-flex;
    }
    .main {
      padding: 0 12px 12px;
    }
    .sentence {
      font-size: 15px;
    }
  }
</style>
