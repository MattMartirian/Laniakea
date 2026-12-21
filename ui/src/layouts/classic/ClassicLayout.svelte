<script lang="ts">
  /**
   * The first layout: folder tree, header with path and view controls,
   * search, tag chips, then items. The tree folds away and its width can be
   * dragged; both are remembered.
   */
  import AppActions from '../../components/AppActions.svelte';
  import Icon from '../../components/Icon.svelte';
  import Header from '../../components/Header.svelte';
  import ItemList from '../../components/ItemList.svelte';
  import SearchBox from '../../components/SearchBox.svelte';
  import Sidebar from '../../components/Sidebar.svelte';
  import TagPanel from '../../components/TagPanel.svelte';
  import TitleBar from '../../components/TitleBar.svelte';
  import Welcome from '../../components/Welcome.svelte';
  import { t } from '../../lib/i18n/index.svelte';
  import { library } from '../../lib/state/library.svelte';
  import type { LayoutProps } from '../types';

  let { onOpenSettings, onRevealHidden, onUnlockAll }: LayoutProps = $props();

  const WIDTH_KEY = 'laniakea.sidebarWidth';
  const FOLDED_KEY = 'laniakea.sidebarFolded';
  const MIN_WIDTH = 200;
  const MAX_WIDTH = 520;
  const NARROW = '(max-width: 760px)';

  /** Drawer state on narrow screens. */
  let sidebarOpen = $state(false);
  /** Folded on wide screens. */
  let folded = $state(localStorage.getItem(FOLDED_KEY) === '1');
  let width = $state(clamp(Number(localStorage.getItem(WIDTH_KEY)) || 272));
  let dragging = $state(false);

  function clamp(value: number): number {
    return Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, Math.round(value)));
  }

  function toggleSidebar(): void {
    if (window.matchMedia(NARROW).matches) {
      sidebarOpen = !sidebarOpen;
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
    if (e.key === 'Escape' && sidebarOpen) sidebarOpen = false;
  }}
/>

<div class={['classic', { dragging }]}>
  <TitleBar />
  <div class="body">
    <div
      class={['sidebar-slot', { open: sidebarOpen, folded }]}
      style:--slot-width="{width}px"
      inert={folded && !sidebarOpen ? true : undefined}
    >
      <Sidebar
        {onRevealHidden}
        {onUnlockAll}
        onNavigate={() => (sidebarOpen = false)}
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
    {#if sidebarOpen}
      <div class="scrim" role="presentation" onclick={() => (sidebarOpen = false)}></div>
    {/if}
    <main id="main" class="main">
      {#if library.home}
        <div class="home-bar">
          <button
            class="btn icon ghost"
            type="button"
            aria-label={t('sidebar.toggle')}
            onclick={toggleSidebar}
          >
            <Icon name="menu" />
          </button>
          <AppActions {onOpenSettings} />
        </div>
        <div class="home"><Welcome /></div>
      {:else}
        <Header {onOpenSettings} onToggleSidebar={toggleSidebar} toolbar alwaysShowMenu />
        <div class="workspace">
          {#if !library.current?.locked}
            <SearchBox />
            <TagPanel />
          {/if}
          <div class="list"><ItemList showViewBar={false} showFolders={false} /></div>
        </div>
      {/if}
    </main>
  </div>
</div>

<style>
  .classic {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  .body {
    position: relative;
    display: flex;
    flex: 1;
    min-height: 0;
  }
  .sidebar-slot {
    position: relative;
    flex: none;
    width: var(--slot-width);
    overflow: hidden;
    transition: width var(--m-view) ease-out;
  }
  .sidebar-slot.folded {
    width: 0;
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
  }
  .workspace {
    display: flex;
    flex-direction: column;
    gap: 10px;
    flex: 1;
    min-height: 0;
    padding: 14px 20px 20px;
  }
  .list {
    flex: 1;
    min-height: 0;
  }
  .home-bar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 14px 20px 12px;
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

  /* Narrow screens: the tree becomes a drawer (base for the mobile view, 0.4). */
  @media (max-width: 760px) {
    .sidebar-slot,
    .sidebar-slot.folded {
      position: absolute;
      inset: 0 auto 0 0;
      width: var(--sidebar-width);
      z-index: 40;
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
    .workspace {
      padding: 10px 12px 12px;
    }
  }
</style>
