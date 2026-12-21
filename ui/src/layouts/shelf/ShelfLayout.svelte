<script lang="ts">
  /**
   * Shelf: a dense, calm workspace in the spirit of professional bookmark
   * managers. Small type, tight folder tree, a single top bar for search and
   * global actions, and a slim title row that holds the view controls.
   */
  import FilterChips from '../../components/FilterChips.svelte';
  import Icon from '../../components/Icon.svelte';
  import JobsIndicator from '../../components/JobsIndicator.svelte';
  import ItemList from '../../components/ItemList.svelte';
  import Logo from '../../components/Logo.svelte';
  import SearchBox from '../../components/SearchBox.svelte';
  import Sidebar from '../../components/Sidebar.svelte';
  import TagFilter from '../../components/TagFilter.svelte';
  import ViewBar from '../../components/ViewBar.svelte';
  import { LOOKS } from '../../components/views/look';
  import type { FolderNode } from '../../lib/api/types';
  import { t } from '../../lib/i18n/index.svelte';
  import { library } from '../../lib/state/library.svelte';
  import { listing } from '../../lib/state/listing.svelte';
  import { toasts } from '../../lib/state/toasts.svelte';
  import type { LayoutProps } from '../types';

  let { onOpenSettings, onRevealHidden, onUnlockAll }: LayoutProps = $props();

  let drawer = $state(false);

  function label(node: FolderNode): string {
    return node.zoneRoot ? t(`zone.${node.zone}`) : node.name;
  }

  const title = $derived(library.current ? label(library.current) : t('zone.root'));
  const parentPath = $derived(library.path.slice(0, -1).map(label).join(' / '));
  const zone = $derived(library.current?.zone ?? 'public');
  const canLockZone = $derived(zone !== 'public' && !library.current?.locked);

  function notYet(action: string): void {
    toasts.show(t('layout.notYet', { action }));
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape' && drawer) drawer = false;
  }}
/>

<div class="shelf">
  <aside class={['side', { open: drawer }]}>
    <div class="brand">
      <Logo size={22} />
      <span class="name">Laniakea</span>
      <button
        class="btn icon ghost small"
        type="button"
        aria-label={t('shelf.newFolder')}
        title={t('shelf.newFolder')}
        onclick={() => notYet(t('shelf.newFolder'))}
      >
        <Icon name="plus" size={16} />
      </button>
    </div>
    <div class="tree">
      <Sidebar
        compact
        showLogo={false}
        showFooter={false}
        {onRevealHidden}
        {onUnlockAll}
        onNavigate={() => (drawer = false)}
      />
    </div>
    <button class="unlock" type="button" onclick={onUnlockAll}>
      <Icon name="key" size={16} />
      {t('master.unlockAll')}
    </button>
  </aside>
  {#if drawer}
    <div class="scrim" role="presentation" onclick={() => (drawer = false)}></div>
  {/if}

  <main id="main" class="main">
    <div class="topbar">
      <button
        class="btn icon ghost menu"
        type="button"
        aria-label={t('sidebar.toggle')}
        onclick={() => (drawer = !drawer)}
      >
        <Icon name="menu" />
      </button>
      <div class="search"><SearchBox /></div>
      <div class="tagfilter"><TagFilter /></div>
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
      <button class="btn primary" type="button" onclick={() => notYet(t('shelf.add'))}>
        <Icon name="plus" size={16} />
        {t('shelf.add')}
      </button>
    </div>

    <div class="titlerow">
      <Icon name={library.current?.locked ? 'lock' : 'folder'} />
      <h1>{title}</h1>
      {#if parentPath}
        <span class="where">{t('shelf.in', { path: parentPath })}</span>
      {/if}
      {#if listing.ready && !library.current?.locked}
        <span class="count" role="status">{t('list.itemCount', { count: listing.total })}</span>
      {/if}
      <div class="spacer"></div>
      <ViewBar />
      <button class="btn ghost" type="button" onclick={() => notYet(t('shelf.export'))}>
        <Icon name="download" size={16} />
        {t('shelf.export')}
      </button>
    </div>

    <div class="chips"><FilterChips /></div>
    <div class="list">
      <ItemList look={LOOKS.compact} showSummary={false} />
    </div>
  </main>
</div>

<style>
  /* Calmer palette and tighter radii, scoped to this layout. */
  .shelf {
    --accent: #e3a95c;
    --accent-strong: #d49444;
    --accent-text: #1d1408;
    --focus: #f0c98f;
    --radius-m: 6px;
    --radius-l: 8px;
    display: grid;
    grid-template-columns: 248px 1fr;
    height: 100%;
    font-size: 13px;
    background: var(--bg);
  }
  :global([data-theme='light']) .shelf {
    --accent: #b66d12;
    --accent-strong: #9c5c0c;
    --accent-text: #ffffff;
    --focus: #b66d12;
  }
  .side {
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--surface-1);
    border-right: 1px solid var(--border);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 48px;
    padding: 0 8px 0 14px;
    border-bottom: 1px solid var(--border);
  }
  .name {
    flex: 1;
    font-weight: 600;
  }
  .small {
    padding: 4px;
  }
  .tree {
    flex: 1;
    min-height: 0;
  }
  .tree :global(.sidebar) {
    border-right: 0;
  }
  .unlock {
    display: flex;
    align-items: center;
    gap: 8px;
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
    min-width: 0;
    min-height: 0;
  }
  .topbar {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 48px;
    padding: 0 12px;
    border-bottom: 1px solid var(--border);
  }
  .search {
    width: min(420px, 40%);
  }
  .tagfilter {
    width: min(280px, 26%);
  }
  .topbar :global(.input) {
    height: 32px;
  }
  .spacer {
    flex: 1;
  }
  .menu {
    display: none;
  }
  .titlerow {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-height: 48px;
    padding: 6px 16px;
    color: var(--text-2);
  }
  h1 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
    color: var(--text);
  }
  .where,
  .count {
    color: var(--text-3);
  }
  .count::before {
    content: '·';
    margin-right: 8px;
  }
  .chips {
    padding: 0 16px;
  }
  .list {
    flex: 1;
    min-height: 0;
    padding: 0 4px 4px;
  }
  .list :global(.listbox) {
    border: 0;
    background: transparent;
  }
  .scrim {
    display: none;
  }
  @media (max-width: 860px) {
    .shelf {
      grid-template-columns: 1fr;
    }
    .side {
      position: fixed;
      inset: 0 auto 0 0;
      z-index: 40;
      width: 280px;
      transform: translateX(-100%);
      visibility: hidden;
      transition:
        transform var(--m-view) ease-out,
        visibility var(--m-view);
    }
    .side.open {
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
    .tagfilter {
      display: none;
    }
    .search {
      flex: 1;
      width: auto;
    }
  }
</style>
