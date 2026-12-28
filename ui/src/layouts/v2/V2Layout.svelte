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
  import BackButton from '../../components/BackButton.svelte';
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
  import { mRise } from '../../lib/motion/transitions';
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
  let folding = $state(false);
  let foldTimer: ReturnType<typeof setTimeout> | undefined;
  let tagsOpen = $state(false);

  // How much room the bar has decides which of its controls fold into a button with a small panel.
  let barWidth = $state(1200);
  const SEARCH_FOLDS = 1060;
  const MODES_FOLD = 900;
  const compactSearch = $derived(barWidth < SEARCH_FOLDS);
  const compactModes = $derived(barWidth < MODES_FOLD);
  let searchOpen = $state(false);
  let searchButton = $state<HTMLButtonElement>();
  $effect(() => {
    if (!compactSearch) searchOpen = false;
  });

  function widthOf(node: HTMLElement): () => void {
    const observer = new ResizeObserver(([entry]) => (barWidth = entry?.contentRect.width ?? barWidth));
    observer.observe(node);
    return () => observer.disconnect();
  }

  /** Puts the cursor in the search box that pops up from the magnifier. */
  function focusSearch(node: HTMLElement): void {
    node.querySelector<HTMLInputElement>('input')?.focus();
  }

  /** A press anywhere else puts the panel away; the text stays in the filter. */
  function pressOutside(event: PointerEvent): void {
    if (!searchOpen) return;
    const target = event.target as Node | null;
    if (target && (searchButton?.contains(target) || (target as Element).closest?.('.search-pop'))) return;
    searchOpen = false;
  }

  function closeSearch(event: KeyboardEvent): void {
    if (event.key !== 'Escape') return;
    event.stopPropagation();
    searchOpen = false;
    searchButton?.focus();
  }

  // The "/" key asks for the search box: when it is folded away, open it.
  onMount(() => {
    const open = () => {
      if (compactSearch) searchOpen = true;
    };
    window.addEventListener('laniakea:search', open);
    return () => window.removeEventListener('laniakea:search', open);
  });

  // The tag bar opens and closes by one number, 0 to 1, that glides toward its target. The bar's
  // height and the files below it both follow that number, so pressing the button again halfway
  // simply turns the glide around from where it is, and nothing is measured or settled at the end.
  let reveal = $state(0);
  let natural = $state(0);

  /** Reports the exact (fractional) height of an element whenever it changes. */
  function measure(node: HTMLElement): () => void {
    const read = () => (natural = node.getBoundingClientRect().height);
    const observer = new ResizeObserver(read);
    observer.observe(node);
    read();
    return () => observer.disconnect();
  }
  let glideFrame = 0;
  let glideLast = 0;
  const wantTags = $derived(tagsOpen && !(library.current?.locked ?? false) && !library.home);
  $effect(() => {
    const target = wantTags ? 1 : 0;
    const duration = motion.duration('view');
    if (duration === 0 || !motion.allowsMovement) {
      reveal = target;
      return;
    }
    if (glideFrame) cancelAnimationFrame(glideFrame);
    glideLast = performance.now();
    const step = (now: number): void => {
      const dt = Math.min(64, now - glideLast);
      glideLast = now;
      // Exponential approach: about 99% of the way after `duration`.
      reveal += (target - reveal) * (1 - Math.exp((-4.6 * dt) / duration));
      if (Math.abs(target - reveal) < 0.002) {
        reveal = target;
        glideFrame = 0;
      } else glideFrame = requestAnimationFrame(step);
    };
    glideFrame = requestAnimationFrame(step);
    return () => {
      if (glideFrame) cancelAnimationFrame(glideFrame);
      glideFrame = 0;
    };
  });

  // This layout draws its own title bar; the native one comes back on leaving.
  onMount(() => {
    void setNativeFrame(false);
    return () => void setNativeFrame(true);
  });

  /** The narrow-window drawer always shows the full sidebar. */
  const rail = $derived(railed && !narrow.current);
  /**
   * One progress value drives the whole trade between tree and icon rail:
   * 0 is the full sidebar, 1 the rail. It is a critically damped spring, so
   * a change of mind at any moment (even many in a row) carries on from the
   * current position and speed: nothing ever jumps. Every moving part is a
   * pure function of it, drawn with transform and opacity only.
   */
  type Phase = 'expanded' | 'moving' | 'rail';
  let phase = $state<Phase>(untrack(() => (rail ? 'rail' : 'expanded')));
  let slot = $state<HTMLElement>();
  let bar = $state<HTMLElement>();
  let progress = untrack(() => (rail ? 1 : 0));
  let speed = 0;
  let frame = 0;

  const centre = (r: DOMRect) => ({ x: r.left + r.width / 2, y: r.top + r.height / 2 });
  const unit = (v: number) => Math.min(1, Math.max(0, v));

  /** The slot's width is a function of the same progress, so its edge (and the bar to drag on it) glides along. */
  const slotWidth = (p: number): string => `${RAIL_WIDTH + (width - RAIL_WIDTH) * (1 - p)}px`;
  let shown = $state(untrack(() => progress));

  function render(p: number): void {
    shown = p;
    if (!slot) return;
    // At once and not with the next update: what follows measures where things are now.
    slot.style.setProperty('--slot-width', slotWidth(p));
    const full = slot.querySelector<HTMLElement>('.layer.full');
    if (full) full.style.opacity = String(unit(1 - p * 4));
    slot.style.setProperty('--rail-in', String(unit((p - 0.55) * 2.2)));
    // The four icons: the rail's own ones travel from their tree row.
    for (const glyph of slot.querySelectorAll<HTMLElement>('.glyph[data-cell]')) {
      const home = glyph.parentElement?.getBoundingClientRect();
      const tree = document
        .getElementById(`tree-${glyph.dataset.cell ?? ROOT_ID}`)
        ?.querySelector<HTMLElement>('.icon')
        ?.getBoundingClientRect();
      if (!home || !tree) continue;
      const a = centre(home);
      const b = centre(tree);
      glyph.style.transform = `translate(${(b.x - a.x) * (1 - p)}px, ${(b.y - a.y) * (1 - p)}px)`;
    }
    // The mark: from its centred place in the full header to the rail's.
    const mark = slot.querySelector<SVGElement>('.layer.icons .logo svg');
    const was = slot.querySelector<SVGElement>('.layer.full .logo svg');
    if (mark && was) {
      const a = centre(was.getBoundingClientRect());
      // The rail's button is centred and never moves, so it gives the resting place.
      const b = centre(mark.parentElement?.getBoundingClientRect() ?? mark.getBoundingClientRect());
      mark.style.transform = `translate(${(a.x - b.x) * (1 - p)}px, 0)`;
    }
    // The selection bar: from the open row to the open cell.
    const row = slot.querySelector<HTMLElement>('.layer.full .row.current');
    const cell = slot.querySelector<HTMLElement>('.layer.icons .marker');
    const cells = slot.querySelector<HTMLElement>('.layer.icons .cells');
    if (!bar) return;
    if (!row || !cell || !cells || library.home) {
      bar.style.opacity = '0';
      return;
    }
    const slotBox = slot.getBoundingClientRect();
    const to = cell.getBoundingClientRect();
    const index = Number(cells.style.getPropertyValue('--index')) || 0;
    const h = cells.getBoundingClientRect().height / (Number(cells.style.getPropertyValue('--count')) || 1);
    const end = { left: to.left, top: cells.getBoundingClientRect().top + index * h, width: to.width, height: h };
    const start = row.getBoundingClientRect();
    const k = 1 - p;
    Object.assign(bar.style, {
      opacity: '1',
      left: `${end.left - slotBox.left}px`,
      top: `${end.top - slotBox.top}px`,
      width: `${end.width}px`,
      height: `${end.height}px`,
      transform: `translate(${(start.left - end.left) * k}px, ${(start.top - end.top) * k}px) scale(${1 + (start.width / end.width - 1) * k}, ${1 + (start.height / end.height - 1) * k})`,
    });
  }

  function settle(target: number): void {
    progress = target;
    speed = 0;
    frame = 0;
    phase = target === 1 ? 'rail' : 'expanded';
    render(target);
    if (bar) bar.style.opacity = '0';
  }

  function step(last: number, target: number, omega: number): void {
    frame = requestAnimationFrame((now) => {
      const dt = Math.min(0.032, (now - last) / 1000);
      // Critically damped spring, integrated in small steps.
      for (let t = 0; t < dt; t += 0.004) {
        const h = Math.min(0.004, dt - t);
        speed += (omega * omega * (target - progress) - 2 * omega * speed) * h;
        progress += speed * h;
      }
      if (Math.abs(target - progress) < 0.0015 && Math.abs(speed) < 0.02) return settle(target);
      render(progress);
      step(now, target, omega);
    });
  }

  $effect(() => {
    const target = rail ? 1 : 0;
    untrack(() => {
      if (target === progress && frame === 0) return;
      cancelAnimationFrame(frame);
      const seconds = motion.duration('view') / 1000;
      if (seconds <= 0) return settle(target);
      phase = 'moving';
      step(performance.now(), target, 6.2 / seconds);
    });
    return () => cancelAnimationFrame(frame);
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
    // Only folding eases the width in CSS; the rest of the time it must follow the progress and the pointer exactly.
    folding = true;
    clearTimeout(foldTimer);
    foldTimer = setTimeout(() => (folding = false), motion.duration('view'));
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
  onpointerdown={pressOutside}
  onkeydown={(e) => {
    if (e.key === 'Escape' && drawerOpen) drawerOpen = false;
  }}
/>

<div class={['v2', { dragging }]}>
  <div
    bind:this={slot}
    class={['sidebar-slot', { open: drawerOpen, folded, folding, welcome: library.home }]}
    data-phase={phase}
    style:--slot-width={slotWidth(shown)}
    style:--full-width="{width}px"
    inert={folded && !drawerOpen ? true : undefined}
  >
    <!-- Both stay in place at their own width and trade places by fading, so the tree never squeezes or pops while the slot resizes. -->
    <div class="travel" bind:this={bar}></div>
    <div class="layer full" inert={phase === 'rail' ? true : undefined}>
      <Sidebar
        {onRevealHidden}
        onNavigate={() => (drawerOpen = false)}
        onHome={() => library.goHome()}
        dragLogo
      />
    </div>
    <div class="layer icons" inert={phase === 'expanded' ? true : undefined}>
      <SidebarRail onHome={() => library.goHome()} onNavigate={() => (drawerOpen = false)} />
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
    <header class="bar" data-tauri-drag-region {@attach widthOf}>
      <div class="lead" data-tauri-drag-region>
      <button
        class="btn icon ghost"
        type="button"
        aria-label={t('sidebar.toggle')}
        onclick={toggleSidebar}
      >
        <Icon name="menu" />
      </button>

      {#if !library.home}
        <BackButton />
        <h1 class="where" data-tauri-drag-region>
          {library.current ? label(library.current) : t('zone.root')}
        </h1>

        {#if !locked}
          {#if compactSearch}
            <button
              bind:this={searchButton}
              class={['btn icon ghost', { on: searchOpen || library.text !== '' }]}
              type="button"
              aria-expanded={searchOpen}
              aria-controls="v2-search-pop"
              title={t('search.label')}
              aria-label={t('search.label')}
              onclick={() => (searchOpen = !searchOpen)}
            >
              <Icon name="search" />
            </button>
          {:else}
            <div class="search"><SearchBox /></div>
          {/if}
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
          <ViewBar folderOptions compact={compactModes} />
        {/if}
      {/if}

      <!-- Always some empty bar to move the window by. -->
      <div class="grab" data-tauri-drag-region></div>
      </div>

      <!-- App buttons and window controls share one row of caption buttons. -->
      <div class="end">
        <AppActions {onOpenSettings} caption />
        <WindowControls />
      </div>

      {#if compactSearch && searchOpen && !locked && !library.home}
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions (Escape closes the panel) -->
        <div id="v2-search-pop" class="search-pop" role="search" onkeydown={closeSearch} {@attach focusSearch} transition:mRise={{ kind: 'micro', distance: -8 }}>
          <SearchBox />
        </div>
      {/if}
    </header>

    {#if library.home}
      <div class="home"><Welcome /></div>
    {:else}
      {#if reveal > 0 || wantTags}
        <div class="tags-reveal" style:height="{reveal * natural}px">
          <div
            id="v2-tags"
            class="tags"
            style:opacity={reveal}
            inert={reveal < 1 || undefined}
            {@attach measure}
          >
            <TagPanel foldable={false} />
          </div>
        </div>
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
  }
  .sidebar-slot.folding {
    transition: width var(--m-view) ease-out;
  }
  /* The strip behind the mark belongs to the slot, not to the tree or the rail: it is always as wide as the slot,
     so opening or closing the sidebar never shows a box of one colour on a strip of another. */
  .sidebar-slot::before {
    content: '';
    position: absolute;
    inset: 0 0 auto;
    height: 52px;
  }
  .sidebar-slot.welcome::before,
  .sidebar-slot:has(:global(.logo:hover))::before {
    background: var(--surface-2);
  }
  .sidebar-slot :global(.sidebar .logo.home.strip),
  .sidebar-slot :global(.rail .logo.logo) {
    background: none;
  }
  .layer {
    position: absolute;
    inset: 0 auto 0 0;
  }
  /* Only the settled-away one is hidden; while moving both draw, faded by progress. */
  [data-phase='rail'] .full,
  [data-phase='expanded'] .icons {
    visibility: hidden;
  }
  /* The tree's own icons wait out the trip: the rail's ones stand in for them. */
  [data-phase='moving'] .full :global(.logo svg),
  [data-phase='rail'] .full :global(.logo svg),
  [data-phase='moving'] .full :global(.tree > li > .row .icon),
  [data-phase='rail'] .full :global(.tree > li > .row .icon) {
    opacity: 0;
  }
  /* The tree's backdrop is the slot's, so the travelling bar shows through. */
  .full :global(.sidebar) {
    background: transparent;
  }
  .travel {
    position: absolute;
    z-index: 0;
    opacity: 0;
    transform-origin: 0 0;
    background: color-mix(in srgb, var(--accent) 16%, var(--surface-1));
    pointer-events: none;
    will-change: transform;
  }
  .sidebar-slot.folded .travel {
    display: none;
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
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    flex: none;
    height: 52px;
    padding-left: 10px;
    user-select: none;
    position: relative;
    min-width: 0;
    /* Whatever does not fit is cut at the edge, never scrolled in: the window buttons stay where they are. */
    overflow-x: clip;
    overflow-y: visible;
  }
  /* Everything but the window buttons. It gets what the buttons leave, and is cut if it needs more. */
  .lead {
    display: flex;
    align-items: center;
    align-self: stretch;
    gap: 10px;
    min-width: 0;
  }
  .lead > :global(.btn.on) {
    color: var(--text);
    background: var(--surface-2);
  }
  .search-pop {
    position: absolute;
    top: calc(100% - 4px);
    left: 10px;
    z-index: 30;
    width: min(360px, calc(100% - 20px));
    padding: 6px;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    background: var(--surface-2);
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.35);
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
    flex: 0 20 260px;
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
    /* Always on top of the rest of the bar, and the last thing to go: the window buttons are never pushed out. */
    position: relative;
    z-index: 2;
    background: var(--bg);
  }
  .grab {
    align-self: stretch;
    flex: 1 1 0;
    min-width: 0;
  }
  /* Only its height changes while it opens. The panel inside is always its full size and just fades in. */
  .tags-reveal {
    position: relative;
    flex: none;
    z-index: 1;
  }
  .tags {
    position: absolute;
    inset: 0 0 auto 0;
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
  }
  @container (max-width: 800px) {
    .tags-toggle {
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
