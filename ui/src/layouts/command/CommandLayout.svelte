<script lang="ts">
  /**
   * Command: almost no chrome. Navigation lives in a Ctrl+K palette and a
   * clickable path; a jump list keeps recent folders one click away, and a
   * status bar teaches the shortcuts. Built for keyboard-first use.
   */
  import { untrack } from 'svelte';
  import CommandPalette from './CommandPalette.svelte';
  import { recent } from './recent.svelte';
  import FilterChips from '../../components/FilterChips.svelte';
  import Icon from '../../components/Icon.svelte';
  import JobsIndicator from '../../components/JobsIndicator.svelte';
  import ItemList from '../../components/ItemList.svelte';
  import Logo from '../../components/Logo.svelte';
  import SearchBox from '../../components/SearchBox.svelte';
  import ViewBar from '../../components/ViewBar.svelte';
  import type { FolderNode } from '../../lib/api/types';
  import { t } from '../../lib/i18n/index.svelte';
  import { library, ROOT_ID } from '../../lib/state/library.svelte';
  import { listing } from '../../lib/state/listing.svelte';
  import type { LayoutProps } from '../types';

  let { onOpenSettings, onUnlockAll }: LayoutProps = $props();

  let palette = $state(false);

  $effect(() => {
    const id = library.currentId;
    if (id !== ROOT_ID) untrack(() => recent.visit(id));
  });

  function label(node: FolderNode): string {
    return node.zoneRoot ? t(`zone.${node.zone}`) : node.name;
  }

  const jumps = $derived(
    recent.ids
      .filter((id) => id !== library.currentId)
      .map((id) => library.find(id))
      .filter((node): node is FolderNode => node !== null),
  );

  const zones = $derived(library.tree.filter((z) => z.zone !== 'public'));

  function onKeydown(event: KeyboardEvent): void {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      palette = !palette;
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="command">
  <header class="strip">
    <button class="home" type="button" aria-label={t('zone.root')} onclick={() => library.navigate(ROOT_ID)}>
      <Logo size={20} />
    </button>
    <nav class="path" aria-label={t('header.breadcrumb')}>
      <ol>
        <li>
          <button type="button" class="crumb" onclick={() => library.navigate(ROOT_ID)}>
            {t('zone.root')}
          </button>
        </li>
        {#each library.path as node, i (node.id)}
          <li>
            <span class="sep" aria-hidden="true">›</span>
            {#if i === library.path.length - 1}
              <span class="crumb current" aria-current="page">
                {#if node.locked}<Icon name="lock" size={14} />{/if}
                {label(node)}
              </span>
            {:else}
              <button type="button" class="crumb" onclick={() => library.navigate(node.id)}>
                {label(node)}
              </button>
            {/if}
          </li>
        {/each}
      </ol>
    </nav>
    <button class="launcher" type="button" aria-keyshortcuts="Control+K" onclick={() => (palette = true)}>
      <Icon name="search" size={16} />
      <span>{t('command.open')}</span>
      <kbd>Ctrl K</kbd>
    </button>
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

  <main id="main" class="main">
    <h1 class="visually-hidden">{library.current ? label(library.current) : t('zone.root')}</h1>
    {#if jumps.length > 0}
      <nav class="jumps" aria-label={t('command.group.recent')}>
        <span class="jumps-label">{t('command.recent')}</span>
        {#each jumps as node (node.id)}
          <button type="button" class="jump" onclick={() => library.navigate(node.id)}>
            <Icon name={node.locked ? 'lock' : 'folder'} size={14} />
            {label(node)}
          </button>
        {/each}
      </nav>
    {/if}
    <div class="tools">
      <div class="search"><SearchBox /></div>
      <div class="chips"><FilterChips /></div>
      <ViewBar />
    </div>
    <div class="list"><ItemList showSummary={false} /></div>
  </main>

  <footer class="status">
    <span role="status">
      {#if listing.ready && !library.current?.locked}
        {library.filtering
          ? t('list.results', { count: listing.total })
          : t('list.itemCount', { count: listing.total })}
      {/if}
    </span>
    {#each zones as z (z.id)}
      <span class={['zone', { open: !z.locked }]}>
        <Icon name={z.locked ? 'lock' : 'unlock'} size={12} />
        {t(z.locked ? 'command.zoneLocked' : 'command.zoneOpen', { zone: t(`zone.${z.zone}`) })}
      </span>
    {/each}
    <span class="hints">{t('command.hints')}</span>
  </footer>
</div>

{#if palette}
  <CommandPalette onClose={() => (palette = false)} {onOpenSettings} {onUnlockAll} />
{/if}

<style>
  .command {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg);
  }
  .strip {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 52px;
    padding: 0 12px;
  }
  .home {
    display: inline-flex;
    padding: 6px;
    border: 0;
    border-radius: var(--radius-s);
    background: none;
    cursor: pointer;
  }
  .home:hover {
    background: var(--surface-2);
  }
  .path {
    flex: 1;
    min-width: 0;
  }
  ol {
    display: flex;
    align-items: center;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
    overflow: hidden;
    white-space: nowrap;
  }
  li {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }
  .sep {
    color: var(--text-3);
  }
  .crumb {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 4px 6px;
    border: 0;
    border-radius: var(--radius-s);
    background: none;
    color: var(--text-2);
    font: inherit;
    font-size: 15px;
    cursor: pointer;
  }
  button.crumb:hover {
    background: var(--surface-2);
    color: var(--text);
  }
  .crumb.current {
    color: var(--text);
    font-weight: 600;
    cursor: default;
  }
  .launcher {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    width: min(340px, 34vw);
    height: 34px;
    padding: 0 8px 0 12px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--surface-1);
    color: var(--text-3);
    font: inherit;
    cursor: pointer;
  }
  .launcher span {
    flex: 1;
    text-align: left;
  }
  .launcher:hover {
    border-color: var(--accent);
  }
  kbd {
    padding: 1px 6px;
    border: 1px solid var(--border);
    border-radius: 4px;
    font-size: 11px;
  }
  .main {
    display: flex;
    flex-direction: column;
    gap: 8px;
    flex: 1;
    min-height: 0;
    padding: 0 20px 8px;
  }
  .jumps {
    display: flex;
    align-items: center;
    gap: 6px;
    overflow-x: auto;
    font-size: 13px;
  }
  .jumps-label {
    color: var(--text-3);
  }
  .jump {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex: none;
    padding: 4px 10px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--surface-1);
    color: var(--text-2);
    font: inherit;
    cursor: pointer;
  }
  .jump:hover {
    color: var(--text);
    border-color: var(--accent);
  }
  .tools {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .search {
    width: min(360px, 100%);
  }
  .chips {
    flex: 1;
    min-width: 0;
  }
  .list {
    flex: 1;
    min-height: 0;
  }
  .status {
    display: flex;
    align-items: center;
    gap: 16px;
    height: 28px;
    padding: 0 16px;
    border-top: 1px solid var(--border);
    background: var(--surface-1);
    font-size: 12px;
    color: var(--text-3);
    white-space: nowrap;
    overflow: hidden;
  }
  .zone {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .zone.open {
    color: var(--warning);
  }
  .hints {
    margin-left: auto;
  }
  @media (max-width: 760px) {
    .launcher span,
    .launcher kbd,
    .hints {
      display: none;
    }
    .launcher {
      width: auto;
    }
    .main {
      padding: 0 10px 8px;
    }
  }
</style>
