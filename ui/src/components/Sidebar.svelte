<script lang="ts">
  import Icon from './Icon.svelte';
  import LockIcon from './LockIcon.svelte';
  import Logo from './Logo.svelte';
  import type { FolderNode } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { formatCount } from '../lib/format';
  import { library, ROOT_ID } from '../lib/state/library.svelte';
  import { windowCommand } from '../lib/native';
  import { mFade } from '../lib/motion/transitions';
  import { settings } from '../lib/state/settings.svelte';
  import { contextMenu } from '../lib/state/contextmenu.svelte';
  import type { MenuContext } from '../lib/menu-actions';

  let {
    onRevealHidden,
    onUnlockAll,
    onNavigate,
    compact = false,
    rail = false,
    showLogo = true,
    showFooter = true,
    onHome,
    dragLogo = false,
  }: {
    onRevealHidden: () => void;
    onUnlockAll: () => void;
    onNavigate: () => void;
    /** Denser rows for layouts that show more at once. */
    compact?: boolean;
    /** Only the logo and one icon per zone, without text. */
    rail?: boolean;
    showLogo?: boolean;
    /** Unlock-everything and reveal buttons at the bottom. */
    showFooter?: boolean;
    /** Makes the logo a button that opens the welcome screen. */
    onHome?: () => void;
    /** The logo fills the top strip, and dragging it moves the window. */
    dragLogo?: boolean;
  } = $props();

  /** On the welcome screen the logo is the current place, not Root. */
  const rootCurrent = $derived(library.currentId === ROOT_ID && !(onHome && library.home));

  let focusedId = $state(ROOT_ID);

  interface Row {
    node: FolderNode | null; // null = Root entry
    id: string;
    parentId: string | null;
  }

  /** Tree rows in visual order; keyboard navigation walks this list (WAI-ARIA tree). */
  const rows = $derived.by(() => {
    const out: Row[] = [{ node: null, id: ROOT_ID, parentId: null }];
    const walk = (nodes: FolderNode[], parentId: string | null) => {
      for (const node of nodes) {
        out.push({ node, id: node.id, parentId });
        if (!rail && library.expanded.has(node.id)) walk(node.children, node.id);
      }
    };
    walk(library.tree, null);
    return out;
  });

  // Keep the roving focus target valid when the tree changes (e.g. after locking).
  $effect(() => {
    if (rows.some((r) => r.id === focusedId)) return;
    // In the rail a nested folder has no row of its own: its zone stands for it.
    const shown = rows.some((r) => r.id === library.currentId);
    focusedId = shown ? library.currentId : (library.path[0]?.id ?? ROOT_ID);
  });

  const DRAG_START_PX = 4;

  /** A click on the logo still opens the welcome screen; only a drag moves the window. */
  function onLogoPointerDown(event: PointerEvent): void {
    if (!dragLogo || event.button !== 0) return;
    const logo = event.currentTarget as HTMLElement;
    const { clientX, clientY } = event;
    const stop = new AbortController();
    const { signal } = stop;
    logo.setPointerCapture(event.pointerId);
    logo.addEventListener(
      'pointermove',
      (e) => {
        if (Math.hypot(e.clientX - clientX, e.clientY - clientY) < DRAG_START_PX) return;
        stop.abort();
        void windowCommand('startDragging');
      },
      { signal },
    );
    logo.addEventListener('pointerup', () => stop.abort(), { signal });
    logo.addEventListener('pointercancel', () => stop.abort(), { signal });
  }

  function label(node: FolderNode): string {
    return node.zoneRoot ? t(`zone.${node.zone}`) : node.name;
  }

  function expandable(node: FolderNode): boolean {
    return !rail && node.children.length > 0;
  }

  /** The open folder; in the rail, the zone it belongs to. */
  function isCurrent(node: FolderNode): boolean {
    return (rail ? library.path[0]?.id : library.currentId) === node.id;
  }

  function select(id: string): void {
    library.navigate(id);
    library.toggleExpanded(id, true);
    focusedId = id;
    onNavigate();
  }

  function focusRow(id: string): void {
    focusedId = id;
    document.getElementById(`tree-${id}`)?.focus();
  }

  function menuContext(node: FolderNode | null): MenuContext {
    if (!node) return { zone: 'public', folder: library.find('zone-public'), open: () => select(ROOT_ID) };
    const protectedOpen = node.zone !== 'public' && !node.locked;
    return {
      zone: node.zone,
      folder: node,
      open: () => select(node.id),
      lockZone: protectedOpen ? () => library.lockZone(node.zone) : undefined,
    };
  }

  /** Right-click on a folder; nested items handle it first. */
  function onNodeContext(event: MouseEvent, node: FolderNode | null): void {
    if (event.defaultPrevented) return;
    event.preventDefault();
    focusedId = node?.id ?? ROOT_ID;
    contextMenu.open(event.clientX, event.clientY, 'folder', menuContext(node));
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === 'ContextMenu' || (event.key === 'F10' && event.shiftKey)) {
      const row = rows.find((r) => r.id === focusedId);
      const el = document.getElementById(`tree-${focusedId}`)?.querySelector('.row');
      if (row && el instanceof HTMLElement) contextMenu.openAt(el, 'folder', menuContext(row.node));
      event.preventDefault();
      return;
    }
    const index = rows.findIndex((r) => r.id === focusedId);
    const row = rows[index];
    if (!row) return;
    const node = row.node;
    const isOpen = node ? library.expanded.has(node.id) : false;
    switch (event.key) {
      case 'ArrowDown':
        if (index < rows.length - 1) focusRow(rows[index + 1].id);
        break;
      case 'ArrowUp':
        if (index > 0) focusRow(rows[index - 1].id);
        break;
      case 'Home':
        focusRow(rows[0].id);
        break;
      case 'End':
        focusRow(rows[rows.length - 1].id);
        break;
      case 'ArrowRight':
        if (node && expandable(node)) {
          if (!isOpen) library.toggleExpanded(node.id, true);
          else focusRow(node.children[0].id);
        }
        break;
      case 'ArrowLeft':
        if (node && isOpen) library.toggleExpanded(node.id, false);
        else if (row.parentId) focusRow(row.parentId);
        break;
      case 'Enter':
      case ' ':
        select(row.id);
        break;
      default:
        return;
    }
    event.preventDefault();
  }
</script>

{#snippet item(node: FolderNode, level: number)}
  {const isOpen = $derived(library.expanded.has(node.id))}
  <!-- svelte-ignore a11y_click_events_have_key_events (the tree element handles keys) -->
  <li
    id={`tree-${node.id}`}
    role="treeitem"
    aria-level={level}
    aria-selected={isCurrent(node)}
    title={rail ? label(node) : undefined}
    aria-expanded={expandable(node) ? isOpen : undefined}
    tabindex={focusedId === node.id ? 0 : -1}
    onclick={(e) => {
      e.stopPropagation();
      select(node.id);
    }}
    oncontextmenu={(e) => onNodeContext(e, node)}
  >
    <div class={['row', { current: isCurrent(node) }]} style:--level={level}>
      <!-- Mouse shortcut only; keyboard users expand with the arrow keys. -->
      <span
        class={['twisty', { open: isOpen, empty: !expandable(node) }]}
        aria-hidden="true"
        onclick={(e) => {
          e.stopPropagation();
          library.toggleExpanded(node.id);
        }}
      >
        <Icon name="chevron" size={14} />
      </span>
      <span class="icon">
        {#if node.zone !== 'public' && (node.zoneRoot || node.locked)}
          {#if node.zone === 'hidden' && node.zoneRoot}
            <Icon name="hidden" />
          {:else}
            <LockIcon open={!node.locked} />
          {/if}
        {:else}
          <Icon name="folder" />
        {/if}
      </span>
      <span class="name">{label(node)}</span>
      {#if node.locked}
        <span class="visually-hidden">{t('tree.locked')}</span>
      {:else if node.count !== undefined && !node.zoneRoot && (node.count > 0 || !expandable(node))}
        <span class="count">{formatCount(node.count)}</span>
      {/if}
    </div>
    {#if expandable(node) && isOpen}
      <ul role="group" transition:mFade>
        {#each node.children as child (child.id)}
          {@render item(child, level + 1)}
        {/each}
      </ul>
    {/if}
  </li>
{/snippet}

<nav class={['sidebar', { compact, rail }]} aria-label={t('sidebar.label')}>
  {#if showLogo}
    {#if onHome}
      <button
        class={['logo', 'home', { on: library.home, strip: dragLogo }]}
        type="button"
        aria-current={library.home ? 'page' : undefined}
        title={t('welcome.open')}
        onpointerdown={onLogoPointerDown}
        onclick={() => {
          onHome();
          onNavigate();
        }}
      >
        <Logo />
        <span>Laniakea</span>
      </button>
    {:else}
      <div class="logo">
        <Logo />
        <span>Laniakea</span>
      </div>
    {/if}
  {/if}

  <!-- One keyboard handler for the whole tree; items only take focus. -->
  <ul class="tree" role="tree" aria-label={t('sidebar.tree')} onkeydown={onKeydown}>
    <!-- svelte-ignore a11y_click_events_have_key_events (the tree element handles keys) -->
    <li
      id={`tree-${ROOT_ID}`}
      role="treeitem"
      aria-level={1}
      aria-selected={rootCurrent}
      title={rail ? t('zone.root') : undefined}
      tabindex={focusedId === ROOT_ID ? 0 : -1}
      onclick={() => select(ROOT_ID)}
      oncontextmenu={(e) => onNodeContext(e, null)}
    >
      <div class={['row', { current: rootCurrent }]} style:--level={1}>
        <span class="twisty empty" aria-hidden="true"></span>
        <span class="icon"><Icon name="home" /></span>
        <span class="name">{t('zone.root')}</span>
      </div>
    </li>
    {#each library.tree as zone (zone.id)}
      {@render item(zone, 1)}
    {/each}
  </ul>

  {#if showFooter && !rail}
    <div class="footer">
      <button class="btn ghost reveal" type="button" onclick={onUnlockAll}>
        <Icon name="key" />
        {t('master.unlockAll')}
      </button>
      {#if !settings.showHiddenZone}
        <button class="btn ghost reveal" type="button" onclick={onRevealHidden}>
          <Icon name="hidden" />
          {t('hidden.show')}
        </button>
      {/if}
    </div>
  {/if}
</nav>

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--surface-1);
    border-right: 1px solid var(--border);
    user-select: none;
  }
  .logo {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 16px 16px 12px;
    font-weight: 650;
    font-size: 16px;
  }
  .home {
    width: calc(100% - 16px);
    margin: 8px 8px 4px;
    padding: 8px;
    border: 0;
    border-radius: var(--radius-s);
    background: none;
    color: var(--text);
    font-family: inherit;
    text-align: left;
    cursor: pointer;
  }
  /* Edge to edge, as tall as the bar beside it. */
  .strip {
    flex: none;
    width: 100%;
    height: 52px;
    margin: 0 0 4px;
    padding: 0 16px;
    border-radius: 0;
  }
  .home:hover,
  .home.on {
    background: var(--surface-2);
  }
  .tree {
    flex: 1;
    overflow: auto;
    margin: 0;
    padding: 4px 8px 12px;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li:focus-visible {
    outline: none;
  }
  li:focus-visible > .row {
    outline: 2px solid var(--focus);
    outline-offset: -2px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 8px 0 calc((var(--level) - 1) * 16px + 4px);
    border-radius: var(--radius-s);
    cursor: pointer;
    color: var(--text-2);
    transition: background-color var(--m-micro) ease-out;
  }
  .row:hover {
    background: var(--surface-2);
    color: var(--text);
  }
  .row.current {
    background: var(--surface-3);
    color: var(--text);
  }
  .twisty {
    display: inline-flex;
    width: 16px;
    color: var(--text-3);
    transition: transform var(--m-micro) ease-out;
  }
  .twisty.open {
    transform: rotate(90deg);
  }
  .twisty.empty {
    visibility: hidden;
  }
  .icon {
    display: inline-flex;
  }
  .name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    color: var(--text-3);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  .compact .row {
    height: 28px;
    font-size: 13px;
  }
  .compact .tree {
    padding-top: 0;
  }
  /* The names stay for screen readers; only the icons are drawn. */
  .rail .name,
  .rail .logo span {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  .rail .twisty,
  .rail .count {
    display: none;
  }
  .rail .logo,
  .rail .row {
    position: relative;
    justify-content: center;
    padding: 0;
  }
  .rail .row {
    height: 40px;
  }
  .footer {
    padding: 8px;
    border-top: 1px solid var(--border);
  }
  .reveal {
    width: 100%;
    color: var(--text-2);
  }
</style>
