<script lang="ts">
  /**
   * Inspector: three panes like a desktop file manager. Folders on the left,
   * items in the middle and a live details panel on the right that follows
   * the cursor, so browsing and checking metadata never need a dialog.
   */
  import InspectorPanel from './InspectorPanel.svelte';
  import FilterChips from '../../components/FilterChips.svelte';
  import Header from '../../components/Header.svelte';
  import Icon from '../../components/Icon.svelte';
  import ItemList from '../../components/ItemList.svelte';
  import SearchBox from '../../components/SearchBox.svelte';
  import Sidebar from '../../components/Sidebar.svelte';
  import TagFilter from '../../components/TagFilter.svelte';
  import Viewer from '../../components/Viewer.svelte';
  import { t } from '../../lib/i18n/index.svelte';
  import { listing } from '../../lib/state/listing.svelte';
  import type { LayoutProps } from '../types';

  let { onOpenSettings, onRevealHidden, onUnlockAll }: LayoutProps = $props();

  let drawer = $state(false);
  let panel = $state(true);
  let viewerIndex = $state<number | null>(null);
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape' && drawer) drawer = false;
  }}
/>

<div class={['inspector', { 'no-panel': !panel }]}>
  <div class={['tree', { open: drawer }]}>
    <Sidebar compact {onRevealHidden} {onUnlockAll} onNavigate={() => (drawer = false)} />
  </div>
  {#if drawer}
    <div class="scrim" role="presentation" onclick={() => (drawer = false)}></div>
  {/if}

  <main id="main" class="center">
    <Header {onOpenSettings} onToggleSidebar={() => (drawer = !drawer)} />
    <div class="work">
      <div class="filters">
        <SearchBox />
        <TagFilter />
        <button
          class={['btn icon', { on: panel }]}
          type="button"
          aria-pressed={panel}
          title={t('inspector.toggle')}
          aria-label={t('inspector.toggle')}
          onclick={() => (panel = !panel)}
        >
          <Icon name="note" />
        </button>
      </div>
      <FilterChips />
      <div class="list">
        <ItemList onOpenItem={(i) => (viewerIndex = i)} />
      </div>
    </div>
  </main>

  {#if panel}
    <div class="side">
      <InspectorPanel onOpen={() => (viewerIndex = Math.max(0, listing.focusedIndex))} />
    </div>
  {/if}
</div>

{#if viewerIndex !== null}
  <Viewer bind:index={viewerIndex} onClose={() => (viewerIndex = null)} />
{/if}

<style>
  .inspector {
    display: grid;
    grid-template-columns: 240px minmax(0, 1fr) 340px;
    height: 100%;
  }
  .inspector.no-panel {
    grid-template-columns: 240px minmax(0, 1fr);
  }
  .tree {
    min-height: 0;
  }
  .center {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .work {
    display: flex;
    flex-direction: column;
    gap: 10px;
    flex: 1;
    min-height: 0;
    padding: 12px 16px 16px;
  }
  .filters {
    display: grid;
    grid-template-columns: 3fr 2fr auto;
    gap: 8px;
  }
  .on {
    border-color: var(--accent);
    color: var(--accent);
  }
  .list {
    flex: 1;
    min-height: 0;
  }
  .side {
    min-height: 0;
  }
  .scrim {
    display: none;
  }
  /* Medium screens: the details panel floats over the list. */
  @media (max-width: 1180px) {
    .inspector,
    .inspector.no-panel {
      grid-template-columns: 220px minmax(0, 1fr);
    }
    .side {
      position: fixed;
      inset: 0 0 0 auto;
      z-index: 30;
      width: min(340px, 90vw);
      box-shadow: -12px 0 32px rgb(0 0 0 / 0.35);
    }
  }
  @media (max-width: 760px) {
    .inspector,
    .inspector.no-panel {
      grid-template-columns: minmax(0, 1fr);
    }
    .tree {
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
    .tree.open {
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
    .filters {
      grid-template-columns: 1fr auto;
    }
    .filters :global(.tagfilter),
    .filters > :nth-child(2) {
      display: none;
    }
  }
</style>
