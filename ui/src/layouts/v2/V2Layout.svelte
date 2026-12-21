<script lang="ts">
  /**
   * The tree layout with the items in charge. One bar at the top holds the
   * path, search, tag filter, sort and view, the app buttons and the window
   * controls; it replaces the native title bar. Tags open on demand under
   * it, and the items sit straight on the page, without a box or counter.
   */
  import { onMount } from 'svelte';
  import AppActions from '../../components/AppActions.svelte';
  import Icon from '../../components/Icon.svelte';
  import ItemList from '../../components/ItemList.svelte';
  import SearchBox from '../../components/SearchBox.svelte';
  import Sidebar from '../../components/Sidebar.svelte';
  import TagPanel from '../../components/TagPanel.svelte';
  import ViewBar from '../../components/ViewBar.svelte';
  import Welcome from '../../components/Welcome.svelte';
  import WindowControls from '../../components/WindowControls.svelte';
  import { LOOKS } from '../../components/views/look';
  import type { FolderNode } from '../../lib/api/types';
  import { t } from '../../lib/i18n/index.svelte';
  import { setNativeFrame } from '../../lib/native';
  import { library, ROOT_ID } from '../../lib/state/library.svelte';
  import type { LayoutProps } from '../types';

  let { onOpenSettings, onRevealHidden, onUnlockAll }: LayoutProps = $props();

  const WIDTH_KEY = 'laniakea.v2.sidebarWidth';
  const FOLDED_KEY = 'laniakea.v2.sidebarFolded';
  const MIN_WIDTH = 200;
  const MAX_WIDTH = 480;
  const NARROW = '(max-width: 760px)';

  let drawerOpen = $state(false);
  let folded = $state(localStorage.getItem(FOLDED_KEY) === '1');
  let width = $state(clamp(Number(localStorage.getItem(WIDTH_KEY)) || 260));
  let dragging = $state(false);
  let tagsOpen = $state(false);

  // This layout draws its own title bar; the native one comes back on leaving.
  onMount(() => {
    void setNativeFrame(false);
    return () => void setNativeFrame(true);
  });

  const locked = $derived(library.current?.locked ?? false);

  function label(node: FolderNode): string {
    return node.zoneRoot ? t(`zone.${node.zone}`) : node.name;
  }

  function clamp(value: number): number {
    return Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, Math.round(value)));
  }

  function toggleSidebar(): void {
    if (window.matchMedia(NARROW).matches) {
      drawerOpen = !drawerOpen;
      return;
    }
    folded = !folded;
    localStorage.setItem(FOLDED_KEY, folded ? '1' : '0');
  }

  function startResize(event: PointerEvent): void {
    const handle = event.currentTarget as HTMLElement;
    handle.setPointerCapture(event.pointerId);
    const startX = event.clientX;
    const startWidth = width;
    dragging = true;
    const move = (e: PointerEvent) => (width = clamp(startWidth + e.clientX - startX));
    const up = () => {
      dragging = false;
      localStorage.setItem(WIDTH_KEY, String(width));
      handle.removeEventListener('pointermove', move);
      handle.removeEventListener('pointerup', up);
      handle.removeEventListener('pointercancel', up);
    };
    handle.addEventListener('pointermove', move);
    handle.addEventListener('pointerup', up);
    handle.addEventListener('pointercancel', up);
  }

  function resizeByKey(event: KeyboardEvent): void {
    const step = event.shiftKey ? 40 : 10;
    if (event.key === 'ArrowLeft') width = clamp(width - step);
    else if (event.key === 'ArrowRight') width = clamp(width + step);
    else return;
    event.preventDefault();
    localStorage.setItem(WIDTH_KEY, String(width));
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape' && drawerOpen) drawerOpen = false;
  }}
/>

<div class={['v2', { dragging }]}>
  <div
    class={['sidebar-slot', { open: drawerOpen, folded }]}
    style:--slot-width="{width}px"
    inert={folded && !drawerOpen ? true : undefined}
  >
    <Sidebar
      {onRevealHidden}
      {onUnlockAll}
      onNavigate={() => (drawerOpen = false)}
      onHome={() => library.goHome()}
    />
    {#if !folded}
      <!-- A focusable separator is the ARIA window-splitter pattern. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div
        class="resizer"
        role="separator"
        tabindex="0"
        aria-orientation="vertical"
        aria-label={t('sidebar.resize')}
        aria-valuemin={MIN_WIDTH}
        aria-valuemax={MAX_WIDTH}
        aria-valuenow={width}
        onpointerdown={startResize}
        onkeydown={resizeByKey}
      ></div>
    {/if}
  </div>
  {#if drawerOpen}
    <div class="scrim" role="presentation" onclick={() => (drawerOpen = false)}></div>
  {/if}

  <main id="main" class="main">
    <!-- The whole bar drags the window; its controls stay clickable. -->
    <header class="bar" data-tauri-drag-region>
      <button
        class="btn icon ghost"
        type="button"
        aria-label={t('sidebar.toggle')}
        onclick={toggleSidebar}
      >
        <Icon name="menu" />
      </button>

      {#if !library.home}
        <nav class="where" aria-label={t('header.breadcrumb')} data-tauri-drag-region>
          {#if library.path.length > 0}
            <button type="button" class="crumb" onclick={() => library.navigate(ROOT_ID)}>
              {t('zone.root')}
            </button>
            {#each library.path.slice(0, -1) as node (node.id)}
              <span class="sep" aria-hidden="true">/</span>
              <button type="button" class="crumb" onclick={() => library.navigate(node.id)}>
                {label(node)}
              </button>
            {/each}
            <span class="sep" aria-hidden="true">/</span>
          {/if}
          <h1>{library.current ? label(library.current) : t('zone.root')}</h1>
        </nav>

        {#if !locked}
          <div class="search"><SearchBox /></div>
          <button
            class={['btn ghost tags-toggle', { on: tagsOpen || library.tags.length > 0 }]}
            type="button"
            aria-expanded={tagsOpen}
            aria-controls="v2-tags"
            title={t('tags.all')}
            onclick={() => (tagsOpen = !tagsOpen)}
          >
            <Icon name="tag" size={16} />
            <span class="tags-label">{t('tags.all')}</span>
            {#if library.tags.length > 0}
              <span class="badge">{library.tags.length}</span>
            {/if}
          </button>
          <ViewBar />
        {/if}
      {/if}

      <div class="end" data-tauri-drag-region>
        <AppActions {onOpenSettings} />
        <div class="window"><WindowControls /></div>
      </div>
    </header>

    {#if library.home}
      <div class="home"><Welcome /></div>
    {:else}
      {#if tagsOpen && !locked}
        <div id="v2-tags" class="tags"><TagPanel foldable={false} /></div>
      {/if}
      <div class="list">
        <ItemList look={LOOKS.flush} showSummary={false} showFolders={false} framed={false} />
      </div>
    {/if}
  </main>
</div>

<style>
  .v2 {
    position: relative;
    display: flex;
    height: 100%;
  }
  .sidebar-slot {
    position: relative;
    flex: none;
    width: var(--slot-width);
    overflow: hidden;
    border-right: 1px solid var(--border);
    transition: width var(--m-view) ease-out;
  }
  .sidebar-slot.folded {
    width: 0;
    border-right: 0;
  }
  .dragging .sidebar-slot {
    transition: none;
  }
  .dragging {
    cursor: col-resize;
    user-select: none;
  }
  .resizer {
    position: absolute;
    inset: 0 -3px 0 auto;
    width: 7px;
    cursor: col-resize;
    touch-action: none;
  }
  .resizer:hover,
  .resizer:focus-visible,
  .dragging .resizer {
    background: color-mix(in srgb, var(--accent) 45%, transparent);
    outline: none;
  }
  .main {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    container-type: inline-size;
  }
  .bar {
    overflow: hidden;
    display: flex;
    align-items: center;
    gap: 10px;
    flex: none;
    height: 62px;
    /* An empty strip above the controls to grab the window by. */
    padding: 10px 0 0 10px;
    user-select: none;
  }
  .where {
    display: flex;
    align-items: baseline;
    gap: 6px;
    flex: 0 1 auto;
    min-width: 48px;
    white-space: nowrap;
    overflow: hidden;
  }
  .crumb {
    padding: 0;
    border: 0;
    background: none;
    color: var(--text-3);
    font-size: 13px;
  }
  .crumb:hover {
    color: var(--text);
    text-decoration: underline;
  }
  .sep {
    color: var(--text-3);
    font-size: 13px;
  }
  h1 {
    margin: 0;
    font-size: 16px;
    font-weight: 650;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .search {
    flex: 1 1 320px;
    min-width: 140px;
    max-width: 520px;
  }
  .tags-toggle {
    gap: 6px;
    font-size: 13px;
    color: var(--text-2);
  }
  .tags-toggle.on {
    color: var(--text);
    background: var(--surface-2);
  }
  .badge {
    min-width: 18px;
    padding: 0 5px;
    border-radius: 9px;
    background: var(--accent);
    color: var(--accent-text);
    font-size: 11px;
    line-height: 18px;
    text-align: center;
  }
  .bar :global(.viewbar) {
    margin-left: 0;
  }
  .end {
    display: flex;
    align-items: center;
    align-self: stretch;
    gap: 8px;
    margin-left: auto;
  }
  /* The window buttons sit at the top edge, like the native ones. */
  .window {
    display: flex;
    align-self: flex-start;
    height: 36px;
    margin-top: -10px;
  }
  .tags {
    flex: none;
    padding: 10px 16px 0;
  }
  .list {
    flex: 1;
    min-height: 0;
    padding: 14px 6px 0 14px;
  }
  .home {
    display: flex;
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
  .scrim {
    display: none;
  }

  /* A narrower window keeps the controls and drops their words first. */
  @container (max-width: 1000px) {
    .tags-label,
    .bar :global(.sort-button > span:not(.caret)) {
      display: none;
    }
  }
  @container (max-width: 840px) {
    .where .crumb,
    .where .sep {
      display: none;
    }
  }

  @media (max-width: 760px) {
    .sidebar-slot,
    .sidebar-slot.folded {
      position: absolute;
      inset: 0 auto 0 0;
      z-index: 40;
      width: var(--sidebar-width);
      background: var(--bg);
      transform: translateX(-100%);
      visibility: hidden;
      transition:
        transform var(--m-view) ease-out,
        visibility var(--m-view);
    }
    .sidebar-slot.open {
      transform: none;
      visibility: visible;
    }
    .scrim {
      display: block;
      position: absolute;
      inset: 0;
      z-index: 39;
      background: rgb(0 0 0 / 0.5);
    }
    .where .crumb,
    .where .sep {
      display: none;
    }
  }
</style>
