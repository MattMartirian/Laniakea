<script lang="ts">
  /**
   * The sidebar when only icons are left: the logo, Root and one cell per
   * zone, stacked and full width. A marker slides to the open place.
   */
  import Icon from './Icon.svelte';
  import LockIcon from './LockIcon.svelte';
  import Logo from './Logo.svelte';
  import type { FolderNode } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { startWindowDragOnMove } from '../lib/native';
  import { library, ROOT_ID } from '../lib/state/library.svelte';
  import { APP_VERSION, SHORT_VERSION } from '../lib/version';

  let {
    onHome,
    onNavigate,
    shown = true,
  }: {
    onHome: () => void;
    onNavigate: () => void;
    /** False while the full sidebar is the one in view. */
    shown?: boolean;
  } = $props();

  interface Cell {
    id: string;
    label: string;
    node: FolderNode | null;
  }

  const cells = $derived<Cell[]>([
    { id: ROOT_ID, label: t('zone.root'), node: null },
    ...library.tree.map((node) => ({ id: node.id, label: t(`zone.${node.zone}`), node })),
  ]);

  /** The open place, or the zone holding the open folder; none on the welcome screen. */
  const currentId = $derived(library.home ? null : (library.path[0]?.id ?? ROOT_ID));
  const index = $derived(cells.findIndex((c) => c.id === currentId));

  function select(id: string): void {
    library.navigate(id);
    library.toggleExpanded(id, true);
    onNavigate();
  }
</script>

<nav class={['rail', { shown }]} aria-label={t('sidebar.label')}>
  <button
    class={['logo', { on: library.home }]}
    type="button"
    aria-current={library.home ? 'page' : undefined}
    aria-label="Laniakea"
    title={t('welcome.open')}
    onpointerdown={startWindowDragOnMove}
    onclick={() => {
      onHome();
      onNavigate();
    }}
  >
    <Logo />
  </button>

  <ul class="cells" style:--index={Math.max(0, index)} style:--count={cells.length}>
    {#each cells as cell (cell.id)}
      <li>
        <button
          class={['cell', { on: cell.id === currentId }]}
          type="button"
          title={cell.label}
          aria-label={cell.label}
          aria-current={cell.id === currentId ? 'page' : undefined}
          onclick={() => select(cell.id)}
        >
          <span class="glyph" data-cell={cell.id}>
            {#if !cell.node}
              <Icon name="home" size={20} />
            {:else if cell.node.zone === 'public'}
              <Icon name="folder" size={20} />
            {:else if cell.node.zone === 'hidden' && cell.node.zoneRoot}
              <Icon name="hidden" size={20} />
            {:else}
              <LockIcon open={!cell.node.locked} />
            {/if}
          </span>
        </button>
      </li>
    {/each}
    <!-- Last, so it never counts as the first cell; drawn behind them. -->
    <li class={['marker', { shown: index >= 0 }]} aria-hidden="true"></li>
  </ul>
  <small class="version" title={t('about.version', { version: APP_VERSION })}>{SHORT_VERSION}</small>
</nav>

<style>
  .rail {
    display: flex;
    flex-direction: column;
    height: 100%;
    user-select: none;
  }
  .logo {
    display: flex;
    align-items: center;
    flex: none;
    height: 52px;
    /* The same place the full sidebar draws it, so the swap shows no move. */
    padding: 0 16px;
    border: 0;
    background: none;
    cursor: pointer;
  }
  .logo:hover,
  .logo.on {
    background: var(--surface-2);
  }
  /* The cells share all the height under the logo, equally. */
  .cells {
    position: relative;
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    margin: 0;
    padding: 0;
    list-style: none;
    isolation: isolate;
    border-top: 1px solid var(--border);
  }
  .cells li:not(.marker) {
    position: relative;
    flex: 1;
    min-height: 0;
    box-sizing: border-box;
  }
  .cells li:not(.marker) + li:not(.marker) {
    border-top: 1px solid var(--border);
    transition: border-color var(--m-micro) ease-out var(--m-view);
  }
  .glyph {
    display: inline-flex;
    will-change: transform;
  }
  .version {
    flex: none;
    padding: 8px 0;
    border-top: 1px solid var(--border);
    color: var(--text-3);
    font-size: 11px;
    text-align: center;
  }
  /* The logo keeps its size however narrow the rail is. */
  .logo :global(svg) {
    flex: none;
  }
  /* Out of view, the lines and marker are gone; they come back once the icons have moved. */
  .rail:not(.shown) .cells,
  .rail:not(.shown) .cells li {
    border-color: transparent;
    transition-delay: 0s;
  }
  .rail:not(.shown) .marker {
    opacity: 0;
    transition-delay: 0s;
  }
  /* One marker slides between the cells; the cells stay see-through. */
  .cells .marker {
    position: absolute;
    inset: 0 0 auto;
    height: calc(100% / var(--count));
    flex: none;
    z-index: -1;
    border: 0;
    background: color-mix(in srgb, var(--accent) 16%, var(--surface-1));
    opacity: 0;
    transform: translateY(calc(var(--index) * 100%));
    transition: opacity var(--m-micro) ease-out var(--m-view);
  }
  .cells .marker.shown {
    opacity: 1;
  }
  :global([data-motion='full']) .cells .marker {
    transition:
      transform var(--m-view) cubic-bezier(0.3, 0, 0, 1),
      opacity var(--m-micro) ease-out;
  }
  .cell {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
    border: 0;
    background: none;
    color: var(--text-3);
    cursor: pointer;
    transition:
      color var(--m-micro) ease-out,
      background-color var(--m-micro) ease-out;
  }
  .cell:hover {
    color: var(--text);
    background: color-mix(in srgb, var(--text) 5%, transparent);
  }
  .cell.on {
    color: var(--text);
  }
  .cell:focus-visible,
  .logo:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: -2px;
  }
</style>
