<script lang="ts">
  /** Subfolders shown above the masonry and cards views. */
  import Icon from './Icon.svelte';
  import type { FolderNode } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { formatCount } from '../lib/format';

  let {
    folders,
    onOpen,
    onContext,
    resizable = false,
  }: {
    folders: FolderNode[];
    onOpen: (folder: FolderNode) => void;
    onContext: (event: MouseEvent, folder: FolderNode) => void;
    /** Caps the strip's height, with a handle below to drag it taller or shorter. */
    resizable?: boolean;
  } = $props();

  const HEIGHT_KEY = 'laniakea.folderStripHeight';
  const MIN_HEIGHT = 42;
  const MAX_HEIGHT = 600;
  let height = $state(clampHeight(Number(localStorage.getItem(HEIGHT_KEY)) || 128));
  let dragging = $state(false);

  function clampHeight(value: number): number {
    return Math.min(MAX_HEIGHT, Math.max(MIN_HEIGHT, Math.round(value)));
  }

  function save(): void {
    localStorage.setItem(HEIGHT_KEY, String(height));
  }

  function startResize(event: PointerEvent): void {
    const handle = event.currentTarget as HTMLElement;
    handle.setPointerCapture(event.pointerId);
    const startY = event.clientY;
    const start = height;
    dragging = true;
    const move = (e: PointerEvent) => (height = clampHeight(start + e.clientY - startY));
    const up = () => {
      dragging = false;
      save();
      handle.removeEventListener('pointermove', move);
      handle.removeEventListener('pointerup', up);
      handle.removeEventListener('pointercancel', up);
    };
    handle.addEventListener('pointermove', move);
    handle.addEventListener('pointerup', up);
    handle.addEventListener('pointercancel', up);
  }

  function resizeByKey(event: KeyboardEvent): void {
    const step = event.shiftKey ? 60 : 20;
    if (event.key === 'ArrowUp') height = clampHeight(height - step);
    else if (event.key === 'ArrowDown') height = clampHeight(height + step);
    else return;
    event.preventDefault();
    save();
  }

  function label(folder: FolderNode): string {
    return folder.zoneRoot ? t(`zone.${folder.zone}`) : folder.name;
  }
</script>

{#if folders.length > 0}
  <ul
    class={['strip', { capped: resizable }]}
    style:max-height={resizable ? `${height}px` : undefined}
    aria-label={t('list.subfolders')}
  >
    {#each folders as folder (folder.id)}
      <li>
        <button
          type="button"
          class="folder"
          onclick={() => onOpen(folder)}
          oncontextmenu={(e) => onContext(e, folder)}
        >
          <Icon name={folder.locked ? 'lock' : 'folder'} size={16} />
          <span class="name">{label(folder)}</span>
          {#if folder.locked}
            <span class="visually-hidden">{t('tree.locked')}</span>
          {:else if folder.count !== undefined && folder.count > 0}
            <span class="count">{formatCount(folder.count)}</span>
          {/if}
        </button>
      </li>
    {/each}
  </ul>
  {#if resizable}
    <!-- A focusable separator is the ARIA window-splitter pattern. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      class={['grip', { dragging }]}
      role="separator"
      tabindex="0"
      aria-orientation="horizontal"
      aria-label={t('list.subfolders.resize')}
      aria-valuemin={MIN_HEIGHT}
      aria-valuemax={MAX_HEIGHT}
      aria-valuenow={height}
      onpointerdown={startResize}
      onkeydown={resizeByKey}
    ></div>
  {/if}
{/if}

<style>
  .strip {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .capped {
    flex: none;
    overflow-y: auto;
    padding: 2px;
  }
  .grip {
    flex: none;
    position: relative;
    height: 9px;
    margin: -4px 0 -2px;
    cursor: row-resize;
    touch-action: none;
  }
  .grip::after {
    content: '';
    position: absolute;
    left: 50%;
    top: 3px;
    width: 40px;
    height: 3px;
    border-radius: 2px;
    background: var(--border);
    translate: -50% 0;
  }
  .grip:hover::after,
  .grip:focus-visible::after,
  .grip.dragging::after {
    width: 100%;
    background: var(--accent);
  }
  .grip:focus-visible {
    outline: none;
  }
  .folder {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 34px;
    padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    background: var(--surface-1);
    color: var(--text-2);
    transition: background-color var(--m-micro) ease-out;
  }
  .folder:hover {
    background: var(--surface-2);
    color: var(--text);
  }
  .name {
    color: var(--text);
  }
  .count {
    font-size: 12px;
    color: var(--text-3);
    font-variant-numeric: tabular-nums;
  }
</style>
