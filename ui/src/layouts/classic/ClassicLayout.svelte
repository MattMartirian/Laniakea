<script lang="ts">
  /** The first layout: folder tree, header with path, filters, then items. */
  import FilterChips from '../../components/FilterChips.svelte';
  import Header from '../../components/Header.svelte';
  import ItemList from '../../components/ItemList.svelte';
  import SearchBox from '../../components/SearchBox.svelte';
  import Sidebar from '../../components/Sidebar.svelte';
  import TagFilter from '../../components/TagFilter.svelte';
  import TitleBar from '../../components/TitleBar.svelte';
  import type { LayoutProps } from '../types';

  let { onOpenSettings, onRevealHidden, onUnlockAll }: LayoutProps = $props();

  let sidebarOpen = $state(false);
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape' && sidebarOpen) sidebarOpen = false;
  }}
/>

<div class="classic">
  <TitleBar />
  <div class="body">
    <div class={['sidebar-slot', { open: sidebarOpen }]}>
      <Sidebar {onRevealHidden} {onUnlockAll} onNavigate={() => (sidebarOpen = false)} />
    </div>
    {#if sidebarOpen}
      <div class="scrim" role="presentation" onclick={() => (sidebarOpen = false)}></div>
    {/if}
    <main id="main" class="main">
      <Header {onOpenSettings} onToggleSidebar={() => (sidebarOpen = !sidebarOpen)} />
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
