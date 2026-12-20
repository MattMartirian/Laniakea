<script lang="ts">
  import './styles/tokens.css';
  import './styles/base.css';
  import FilterChips from './components/FilterChips.svelte';
  import Header from './components/Header.svelte';
  import HiddenDialog from './components/HiddenDialog.svelte';
  import ItemList from './components/ItemList.svelte';
  import SearchBox from './components/SearchBox.svelte';
  import SettingsDialog from './components/SettingsDialog.svelte';
  import Sidebar from './components/Sidebar.svelte';
  import TagFilter from './components/TagFilter.svelte';
  import TitleBar from './components/TitleBar.svelte';
  import Toasts from './components/Toasts.svelte';
  import ContextMenu from './components/ContextMenu.svelte';
  import MasterDialog from './components/MasterDialog.svelte';
  import { contextMenu, wantsNativeMenu } from './lib/state/contextmenu.svelte';
  import { i18n, t } from './lib/i18n/index.svelte';
  import { applyMotionToDocument, motion } from './lib/motion/index.svelte';
  import { library } from './lib/state/library.svelte';
  import { settings } from './lib/state/settings.svelte';

  let hiddenDialog = $state<HiddenDialog>();
  let settingsDialog = $state<SettingsDialog>();
  let masterDialog = $state<MasterDialog>();
  let sidebarOpen = $state(false);

  void library.refresh();

  $effect(() => {
    void motion.level;
    applyMotionToDocument();
  });

  $effect(() => {
    document.documentElement.dataset.theme = settings.theme;
    document.documentElement.lang = i18n.locale;
  });

  function isTyping(target: EventTarget | null): boolean {
    return target instanceof HTMLElement && target.closest('input, textarea, select') !== null;
  }

  /**
   * Replaces the browser menu everywhere except text fields and dialogs,
   * where copy, paste and spelling must keep working.
   */
  function onContextMenu(event: MouseEvent): void {
    if (event.defaultPrevented || wantsNativeMenu(event.target)) return;
    event.preventDefault();
    contextMenu.open(event.clientX, event.clientY, 'background', {
      zone: library.current?.zone ?? 'public',
      refresh: () => void library.refresh(),
    });
  }

  function onKeydown(event: KeyboardEvent): void {
    // Panic shortcut (ARQ-06): locks every protected zone of this session.
    if (event.ctrlKey && event.shiftKey && event.key.toLowerCase() === 'l') {
      event.preventDefault();
      void library.lockAll();
    } else if (event.key === '/' && !isTyping(event.target)) {
      event.preventDefault();
      document.getElementById('search-input')?.focus();
    } else if (event.key === 'Escape' && sidebarOpen) {
      sidebarOpen = false;
    }
  }
</script>

<svelte:window onkeydown={onKeydown} oncontextmenu={onContextMenu} />

<a class="skip" href="#main">{t('app.skip')}</a>

<div class="app">
  <TitleBar />
  <div class="body">
    <div class={['sidebar-slot', { open: sidebarOpen }]}>
      <Sidebar
        onRevealHidden={() => hiddenDialog?.open()}
        onUnlockAll={() => masterDialog?.open()}
        onNavigate={() => (sidebarOpen = false)}
      />
    </div>
    {#if sidebarOpen}
      <div class="scrim" role="presentation" onclick={() => (sidebarOpen = false)}></div>
    {/if}
    <main id="main" class="main">
      <Header
        onOpenSettings={() => settingsDialog?.open()}
        onToggleSidebar={() => (sidebarOpen = !sidebarOpen)}
      />
      <div class="workspace">
        <div class="filters">
          <SearchBox />
          <TagFilter />
        </div>
        <FilterChips />
        <div class="list"><ItemList /></div>
      </div>
    </main>
  </div>
</div>

<HiddenDialog bind:this={hiddenDialog} />
<SettingsDialog bind:this={settingsDialog} />
<MasterDialog bind:this={masterDialog} onOpenSettings={() => settingsDialog?.open()} />
<ContextMenu />
<Toasts />

<style>
  .app {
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
    flex: none;
    width: var(--sidebar-width);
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
  .filters {
    display: grid;
    grid-template-columns: 3fr 2fr;
    gap: 10px;
  }
  .list {
    flex: 1;
    min-height: 0;
  }
  .skip {
    position: absolute;
    left: 8px;
    top: -40px;
    z-index: 100;
    padding: 6px 10px;
    background: var(--accent);
    color: var(--accent-text);
    border-radius: var(--radius-s);
  }
  .skip:focus {
    top: 8px;
  }
  .scrim {
    display: none;
  }

  /* Narrow screens: the tree becomes a drawer (base for the mobile view, 0.4). */
  @media (max-width: 760px) {
    .sidebar-slot {
      position: absolute;
      inset: 0 auto 0 0;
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
    .filters {
      grid-template-columns: 1fr;
    }
    .workspace {
      padding: 10px 12px 12px;
    }
  }
</style>
