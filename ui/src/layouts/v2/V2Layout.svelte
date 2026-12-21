<script lang="ts">
  /**
   * The tree layout with the items in charge. One bar at the top holds the
   * path, search, tag filter, sort and view, the app buttons and the window
   * controls; it replaces the native title bar. Tags open on demand under
   * it, and the items sit straight on the page, without a box or counter.
   */
  import { onMount, untrack } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
  import AppActions from '../../components/AppActions.svelte';
  import Icon from '../../components/Icon.svelte';
  import ItemList from '../../components/ItemList.svelte';
  import SearchBox from '../../components/SearchBox.svelte';
  import Sidebar from '../../components/Sidebar.svelte';
  import SidebarRail from '../../components/SidebarRail.svelte';
  import TagPanel from '../../components/TagPanel.svelte';
  import ViewBar from '../../components/ViewBar.svelte';
  import Welcome from '../../components/Welcome.svelte';
  import WindowControls from '../../components/WindowControls.svelte';
  import { LOOKS } from '../../components/views/look';
  import type { FolderNode } from '../../lib/api/types';
  import { t } from '../../lib/i18n/index.svelte';
  import { setNativeFrame } from '../../lib/native';
  import { motion } from '../../lib/motion/index.svelte';
  import { library, ROOT_ID } from '../../lib/state/library.svelte';
  import type { LayoutProps } from '../types';

  let { onOpenSettings, onRevealHidden, onUnlockAll }: LayoutProps = $props();

  const WIDTH_KEY = 'laniakea.v2.sidebarWidth';
  const FOLDED_KEY = 'laniakea.v2.sidebarFolded';
  const RAIL_KEY = 'laniakea.v2.sidebarRail';
  const MIN_WIDTH = 200;
  const MAX_WIDTH = 480;
  const RAIL_WIDTH = 56; // keep in step with --rail-width in the styles
  /** Dragging the edge further left than this leaves only the icons. */
  const RAIL_SNAP = 130;
  const narrow = new MediaQuery('(max-width: 760px)');

  let drawerOpen = $state(false);
  let folded = $state(localStorage.getItem(FOLDED_KEY) === '1');
  let width = $state(clamp(Number(localStorage.getItem(WIDTH_KEY)) || 260));
  let railed = $state(localStorage.getItem(RAIL_KEY) === '1');
  let dragging = $state(false);
  let slot = $state<HTMLElement>();
  let tagsOpen = $state(false);

  // This layout draws its own title bar; the native one comes back on leaving.
  onMount(() => {
    void setNativeFrame(false);
    return () => void setNativeFrame(true);
  });

  /** The narrow-window drawer always shows the full sidebar. */
  const rail = $derived(railed && !narrow.current);
  let wasRail = untrack(() => rail);
  const EASE = 'cubic-bezier(0.22, 1, 0.36, 1)';

  /**
   * Choreography between the tree and the icon rail. The rail's four icons
   * are the movers both ways (transform only, never hidden on the way), and
   * a bar travels from the selected row to the selected cell, or back.
   */
  $effect(() => {
    const now = rail;
    if (now === wasRail) return;
    wasRail = now;
    const duration = motion.duration('view');
    if (duration <= 0 || !slot) return;
    const slotBox = slot.getBoundingClientRect();
    const centre = (r: DOMRect) => ({ x: r.left + r.width / 2, y: r.top + r.height / 2 });
    const timing = { duration, easing: EASE } as const;
    const treeIcons: HTMLElement[] = [];

    for (const glyph of document.querySelectorAll<HTMLElement>('.glyph[data-cell]')) {
      const icon = document
        .getElementById(`tree-${glyph.dataset.cell ?? ROOT_ID}`)
        ?.querySelector<HTMLElement>('.icon');
      if (!icon) continue;
      const a = centre(icon.getBoundingClientRect());
      const b = centre(glyph.getBoundingClientRect());
      const off = `translate(${a.x - b.x}px, ${a.y - b.y}px)`;
      // The tree's own copy stays out of sight while the rail's one travels.
      icon.style.opacity = '0';
      treeIcons.push(icon);
      glyph.animate(
        now ? [{ transform: off }, { transform: 'none' }] : [{ transform: 'none' }, { transform: off }],
        { ...timing, fill: 'both' },
      );
    }

    // The selection bar: from the open row to the open cell, or back.
    const row = document.querySelector<HTMLElement>('.layer.full .row.current');
    const cell = document.querySelector<HTMLElement>('.layer.icons .marker');
    let bar: HTMLElement | undefined;
    if (row && cell && !library.home) {
      const [from, to] = [row, cell].map((el) => el.getBoundingClientRect());
      const [start, end] = now ? [from, to] : [to, from];
      bar = document.createElement('div');
      bar.className = 'travel';
      Object.assign(bar.style, {
        left: `${end.left - slotBox.left}px`,
        top: `${end.top - slotBox.top}px`,
        width: `${end.width}px`,
        height: `${end.height}px`,
      });
      slot.prepend(bar);
      const move = `translate(${start.left - end.left}px, ${start.top - end.top}px) scale(${start.width / end.width}, ${start.height / end.height})`;
      bar.animate([{ transform: move }, { transform: 'none' }], timing);
    }

    window.setTimeout(() => {
      bar?.remove();
      for (const icon of treeIcons) icon.style.opacity = '';
      for (const glyph of document.querySelectorAll<HTMLElement>('.glyph[data-cell]'))
        for (const animation of glyph.getAnimations()) animation.cancel();
    }, duration + 30);
  });

  const locked = $derived(library.current?.locked ?? false);

  function label(node: FolderNode): string {
    return node.zoneRoot ? t(`zone.${node.zone}`) : node.name;
  }

  function clamp(value: number): number {
    return Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, Math.round(value)));
  }

  function toggleSidebar(): void {
    if (narrow.current) {
      drawerOpen = !drawerOpen;
      return;
    }
    folded = !folded;
    localStorage.setItem(FOLDED_KEY, folded ? '1' : '0');
  }

  /** Follows the edge: below the snap point only icons stay, never a cut-off tree. */
  function resizeTo(value: number): void {
    railed = value < RAIL_SNAP;
    if (!railed) width = clamp(value);
  }

  function saveSize(): void {
    localStorage.setItem(WIDTH_KEY, String(width));
    localStorage.setItem(RAIL_KEY, railed ? '1' : '0');
  }

  function startResize(event: PointerEvent): void {
    const handle = event.currentTarget as HTMLElement;
    handle.setPointerCapture(event.pointerId);
    const startX = event.clientX;
    const startWidth = railed ? RAIL_WIDTH : width;
    dragging = true;
    const move = (e: PointerEvent) => resizeTo(startWidth + e.clientX - startX);
    const up = () => {
      dragging = false;
      saveSize();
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
    if (event.key === 'ArrowLeft') resizeTo(railed || width === MIN_WIDTH ? RAIL_WIDTH : clamp(width - step));
    else if (event.key === 'ArrowRight') resizeTo(railed ? MIN_WIDTH : width + step);
    else return;
    event.preventDefault();
    saveSize();
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape' && drawerOpen) drawerOpen = false;
  }}
/>

<div class={['v2', { dragging }]}>
  <div
    bind:this={slot}
    class={['sidebar-slot', { open: drawerOpen, folded }]}
    style:--slot-width="{rail ? RAIL_WIDTH : width}px"
    style:--full-width="{width}px"
    inert={folded && !drawerOpen ? true : undefined}
  >
    <!-- Both stay in place at their own width and trade places by fading, so the tree never squeezes or pops while the slot resizes. -->
    <div class={['layer', 'full', { off: rail }]} inert={rail ? true : undefined}>
      <Sidebar
        {onRevealHidden}
        onNavigate={() => (drawerOpen = false)}
        onHome={() => library.goHome()}
        dragLogo
      />
    </div>
    <div class={['layer', 'icons', { off: !rail }]} inert={rail ? undefined : true}>
      <SidebarRail shown={rail} onHome={() => library.goHome()} onNavigate={() => (drawerOpen = false)} />
    </div>
  </div>
  {#if !folded && !narrow.current}
    <!-- A focusable separator is the ARIA window-splitter pattern. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      class="resizer"
      role="separator"
      tabindex="0"
      aria-orientation="vertical"
      aria-label={t('sidebar.resize')}
      aria-valuemin={RAIL_WIDTH}
      aria-valuemax={MAX_WIDTH}
      aria-valuenow={rail ? RAIL_WIDTH : width}
      onpointerdown={startResize}
      onkeydown={resizeByKey}
    ></div>
  {/if}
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
        <h1 class="where" data-tauri-drag-region>
          {library.current ? label(library.current) : t('zone.root')}
        </h1>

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
          <ViewBar folderOptions />
        {/if}
      {/if}

      <!-- Always some empty bar to move the window by. -->
      <div class="grab" data-tauri-drag-region></div>

      <!-- App buttons and window controls share one row of caption buttons. -->
      <div class="end">
        <AppActions {onOpenSettings} caption />
        <WindowControls />
      </div>
    </header>

    {#if library.home}
      <div class="home"><Welcome /></div>
    {:else}
      {#if tagsOpen && !locked}
        <div id="v2-tags" class="tags"><TagPanel foldable={false} /></div>
      {/if}
      <div class="list">
        <ItemList look={LOOKS.flush} showSummary={false} inlineFolders framed={false} />
      </div>
    {/if}
  </main>
</div>

<style>
  .v2 {
    --rail-width: 56px;
    position: relative;
    display: flex;
    height: 100%;
  }
  .sidebar-slot {
    position: relative;
    flex: none;
    width: var(--slot-width);
    max-width: 40vw;
    overflow: hidden;
    background: var(--surface-1);
    border-right: 1px solid var(--border);
    transition: width var(--m-view) ease-out;
  }
  .layer {
    position: absolute;
    inset: 0 auto 0 0;
    transition:
      opacity var(--m-micro) ease-out,
      visibility var(--m-micro);
  }
  .layer.off {
    opacity: 0;
    visibility: hidden;
  }
  /* The tree's labels leave quickly, and return once the icons are on their way. */
  .full.off {
    transition-duration: calc(var(--m-micro) * 0.7), var(--m-micro);
  }
  .full:not(.off) {
    transition-delay: 70ms, 0s;
  }
  /* The rail draws no fade of its own: its icons and lines handle that. */
  .icons,
  .icons.off {
    opacity: 1;
  }
  .icons.off {
    transition: visibility 0s linear calc(var(--m-view) + 40ms);
  }
  /* The tree's backdrop is the slot's, so the travelling bar shows through. */
  .full :global(.sidebar) {
    background: transparent;
  }
  .sidebar-slot :global(.travel) {
    position: absolute;
    z-index: 0;
    transform-origin: 0 0;
    background: color-mix(in srgb, var(--accent) 16%, var(--surface-1));
    pointer-events: none;
    will-change: transform;
  }
  .full {
    width: var(--full-width);
  }
  .icons {
    width: var(--rail-width);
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
    /* Over the edge, reaching a little into both sides. */
    position: relative;
    z-index: 5;
    flex: none;
    width: 9px;
    margin: 0 -4px 0 -5px;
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
    display: flex;
    align-items: center;
    gap: 10px;
    flex: none;
    height: 52px;
    padding-left: 10px;
    user-select: none;
  }
  .where {
    flex: 0 1 auto;
    min-width: 48px;
    margin: 0;
    font-size: 16px;
    font-weight: 650;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .search {
    /* Gives way before the folder's name does. */
    flex: 0 20 360px;
    min-width: 110px;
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
    flex: none;
  }
  .grab {
    align-self: stretch;
    flex: 1 0 96px;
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
  @container (max-width: 1200px) {
    .tags-label,
    .bar :global(.sort-button > span:not(.caret)) {
      display: none;
    }
  }
  /* Then controls give way one by one, so the grab area and the window
     buttons always fit. The tree still shows which folder is open. */
  @container (max-width: 800px) {
    .where {
      display: none;
    }
    .search {
      min-width: 60px;
    }
  }
  @container (max-width: 750px) {
    .bar :global(.modes) {
      display: none;
    }
  }
  @container (max-width: 615px) {
    .bar :global(.viewbar) {
      display: none;
    }
  }
  @container (max-width: 555px) {
    .tags-toggle {
      display: none;
    }
    .grab {
      flex-basis: 40px;
    }
  }

  @media (max-width: 760px) {
    .sidebar-slot,
    .sidebar-slot.folded {
      position: absolute;
      inset: 0 auto 0 0;
      z-index: 40;
      width: var(--sidebar-width);
      max-width: none;
      background: var(--bg);
      transform: translateX(-100%);
      visibility: hidden;
      transition:
        transform var(--m-view) ease-out,
        visibility var(--m-view);
    }
    .full {
      width: 100%;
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
  }
</style>
