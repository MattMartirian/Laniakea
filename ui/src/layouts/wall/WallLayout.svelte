<script lang="ts">
  /**
   * Wall: the content is the interface. A full-bleed masonry of bare images,
   * subfolders as tabs along the top, and every control in a floating dock
   * at the bottom where a thumb reaches it. Designed phone-first; on a wide
   * screen it becomes an immersive gallery. Opening an item goes full screen.
   */
  import Sheet from './Sheet.svelte';
  import FilterChips from '../../components/FilterChips.svelte';
  import Icon from '../../components/Icon.svelte';
  import JobsIndicator from '../../components/JobsIndicator.svelte';
  import ItemList from '../../components/ItemList.svelte';
  import SearchBox from '../../components/SearchBox.svelte';
  import Sidebar from '../../components/Sidebar.svelte';
  import TagFilter from '../../components/TagFilter.svelte';
  import Viewer from '../../components/Viewer.svelte';
  import { LOOKS } from '../../components/views/look';
  import type { FolderNode } from '../../lib/api/types';
  import { t } from '../../lib/i18n/index.svelte';
  import { library, ROOT_ID } from '../../lib/state/library.svelte';
  import type { LayoutProps } from '../types';

  let { onOpenSettings, onRevealHidden, onUnlockAll }: LayoutProps = $props();

  let sheet = $state<'folders' | 'search' | null>(null);
  let viewerIndex = $state<number | null>(null);
  let width = $state(1200);

  /** Two columns on a phone, roomy columns on a desktop. */
  const look = $derived({ ...LOOKS.bare, minColumn: width < 600 ? 140 : 220 });

  function label(node: FolderNode): string {
    return node.zoneRoot ? t(`zone.${node.zone}`) : node.name;
  }

  const title = $derived(library.current ? label(library.current) : t('zone.root'));
  const tabs = $derived(library.current ? library.current.children : library.tree);
  const parentId = $derived(library.path.at(-2)?.id ?? ROOT_ID);
</script>

<svelte:window bind:innerWidth={width} />

<div class="wall">
  <header class="top">
    {#if library.currentId !== ROOT_ID}
      <button
        class="btn icon ghost"
        type="button"
        aria-label={t('wall.up')}
        onclick={() => library.navigate(parentId)}
      >
        <Icon name="chevron" />
      </button>
    {/if}
    <h1>
      {#if library.current?.locked}<Icon name="lock" size={18} />{/if}
      {title}
    </h1>
    {#if tabs.length > 0 && !library.current?.locked}
      <nav class="tabs" aria-label={t('wall.subfolders')}>
        {#each tabs as node (node.id)}
          <button type="button" class="tab" onclick={() => library.navigate(node.id)}>
            {#if node.locked}<Icon name="lock" size={14} />{/if}
            {label(node)}
          </button>
        {/each}
      </nav>
    {/if}
  </header>

  <main id="main" class="gallery">
    <ItemList
      mode="masonry"
      {look}
      showSummary={false}
      showFolders={false}
      onOpenItem={(i) => (viewerIndex = i)}
    />
  </main>

  <nav class="dock" aria-label={t('wall.dock')}>
    <button
      type="button"
      class="dock-btn"
      aria-label={t('wall.folders')}
      title={t('wall.folders')}
      onclick={() => (sheet = 'folders')}
    >
      <Icon name="folder" size={20} />
    </button>
    <button
      type="button"
      class={['dock-btn', { on: library.filtering }]}
      aria-label={library.filtering ? `${t('wall.search')} (${t('wall.filtering')})` : t('wall.search')}
      title={t('wall.search')}
      onclick={() => (sheet = 'search')}
    >
      <Icon name="search" size={20} />
      {#if library.filtering}<span class="dot" aria-hidden="true"></span>{/if}
    </button>
    <span class="sep" aria-hidden="true"></span>
    <button
      type="button"
      class="dock-btn"
      aria-label={t('master.unlockAll')}
      title={t('master.unlockAll')}
      onclick={onUnlockAll}
    >
      <Icon name="key" size={20} />
    </button>
    <button
      type="button"
      class="dock-btn"
      aria-label={t('header.lockAll')}
      title={t('header.lockAll.hint')}
      aria-keyshortcuts="Control+Shift+L"
      onclick={() => library.lockAll()}
    >
      <Icon name="shield" size={20} />
    </button>
    <JobsIndicator ghost />
    <button
      type="button"
      class="dock-btn"
      aria-label={t('settings.open')}
      title={t('settings.open')}
      onclick={onOpenSettings}
    >
      <Icon name="gear" size={20} />
    </button>
  </nav>
</div>

{#if sheet === 'folders'}
  <Sheet title={t('wall.folders')} onClose={() => (sheet = null)}>
    <div class="tree">
      <Sidebar
        showLogo={false}
        showFooter={false}
        {onRevealHidden}
        onNavigate={() => (sheet = null)}
      />
    </div>
  </Sheet>
{:else if sheet === 'search'}
  <Sheet title={t('wall.search')} onClose={() => (sheet = null)}>
    <SearchBox />
    <TagFilter />
    <FilterChips />
  </Sheet>
{/if}

{#if viewerIndex !== null}
  <Viewer bind:index={viewerIndex} onClose={() => (viewerIndex = null)} />
{/if}

<style>
  .wall {
    position: relative;
    display: flex;
    flex-direction: column;
    height: 100%;
    background: color-mix(in srgb, var(--bg) 65%, black);
  }
  :global([data-scheme='light']) .wall {
    background: color-mix(in srgb, var(--bg) 50%, white);
  }
  .top {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 56px;
    padding: 8px 12px;
  }
  .top .btn :global(svg) {
    transform: rotate(180deg);
  }
  h1 {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex: none;
    margin: 0 8px 0 4px;
    font-size: 22px;
    font-weight: 700;
    letter-spacing: -0.01em;
  }
  .tabs {
    display: flex;
    gap: 4px;
    min-width: 0;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .tab {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex: none;
    padding: 6px 12px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--text-2);
    font: inherit;
    font-size: 14px;
    cursor: pointer;
  }
  .tab:hover {
    background: var(--surface-2);
    color: var(--text);
  }
  .gallery {
    flex: 1;
    min-height: 0;
  }
  .gallery :global(.content) {
    gap: 0;
  }
  .gallery :global(.listbox) {
    border: 0;
    border-radius: 0;
    background: transparent;
  }
  /* Room at the end of the wall so the dock never hides the last images. */
  .gallery :global(.canvas) {
    margin-bottom: 96px;
  }
  .gallery :global(.content > :not(.listbox)) {
    margin: 0 12px;
  }
  .dock {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 18px;
    z-index: 20;
    display: flex;
    align-items: center;
    gap: 4px;
    width: max-content;
    margin-inline: auto;
    padding: 6px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: color-mix(in srgb, var(--surface-1) 82%, transparent);
    backdrop-filter: blur(14px);
    box-shadow: 0 12px 36px rgb(0 0 0 / 0.45);
  }
  .dock-btn {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 44px;
    border: 0;
    border-radius: 999px;
    background: none;
    color: var(--text-2);
    cursor: pointer;
    transition: background-color var(--m-micro) ease-out;
  }
  .dock-btn:hover {
    background: var(--surface-3);
    color: var(--text);
  }
  .dock-btn.on {
    color: var(--accent);
  }
  .dot {
    position: absolute;
    top: 9px;
    right: 9px;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent);
  }
  .sep {
    width: 1px;
    height: 24px;
    margin: 0 4px;
    background: var(--border);
  }
  .tree {
    height: min(420px, 55vh);
  }
  .tree :global(.sidebar) {
    border-right: 0;
    background: transparent;
  }
  @media (max-width: 760px) {
    h1 {
      font-size: 18px;
    }
    .top {
      flex-wrap: wrap;
    }
    .tabs {
      flex-basis: 100%;
    }
  }
</style>
