<script lang="ts">
  import Icon from './Icon.svelte';
  import Thumb from './Thumb.svelte';
  import type { FolderNode, Item } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { formatCount, formatDate, formatSize } from '../lib/format';

  export type RowData =
    | { type: 'folder'; folder: FolderNode }
    | { type: 'item'; item: Item }
    | { type: 'loading' };

  let {
    data,
    index,
    active,
    selected,
    onToggle,
    onMenu,
  }: {
    data: RowData;
    index: number;
    active: boolean;
    selected: boolean;
    onToggle: (event: MouseEvent) => void;
    onMenu: (button: HTMLElement) => void;
  } = $props();

  function folderLabel(folder: FolderNode): string {
    return folder.zoneRoot ? t(`zone.${folder.zone}`) : folder.name;
  }
</script>

<div
  id={`row-${index}`}
  class={['row', { active, selected }]}
  role="row"
  aria-rowindex={index + 1}
  aria-selected={data.type === 'item' ? selected : undefined}
>
  {#if data.type === 'loading'}
    <div class="cell check" role="gridcell"></div>
    <div class="cell main" role="gridcell">
      <span class="skeleton thumb"></span>
      <span class="skeleton text"></span>
      <span class="visually-hidden">{t('list.loading')}</span>
    </div>
  {:else if data.type === 'folder'}
    <div class="cell check" role="gridcell"></div>
    <div class="cell main" role="gridcell">
      <Thumb kind="folder" />
      <span class="text">
        <span class="name">{folderLabel(data.folder)}</span>
        <span class="meta">
          {#if data.folder.locked}
            <Icon name="lock" size={12} />
            {t('tree.locked')}
          {:else if data.folder.count === 0 && data.folder.children.length > 0}
            {t('list.folderCount', { count: data.folder.children.length })}
          {:else if data.folder.count !== undefined && !data.folder.zoneRoot}
            {t('list.itemCount', { count: data.folder.count })}
          {:else}
            {t('list.folder')}
          {/if}
        </span>
      </span>
    </div>
  {:else}
    {const item = $derived(data.item)}
    <div class="cell check" role="gridcell">
      <input
        type="checkbox"
        tabindex="-1"
        checked={selected}
        aria-label={t('list.select', { name: item.name })}
        onclick={(e) => {
          e.stopPropagation();
          onToggle(e);
        }}
      />
    </div>
    <div class="cell main" role="gridcell">
      <Thumb kind={item.kind} />
      <span class="text">
        <span class="name">{item.name}</span>
        <span class="meta">{formatDate(item.modified)} · {formatSize(item.size)}</span>
      </span>
    </div>
    <div class="cell tags" role="gridcell">
      {#each item.tags.slice(0, 3) as tag (tag)}
        <span class="tag">{tag}</span>
      {/each}
      {#if item.tags.length > 3}
        <span class="more">+{formatCount(item.tags.length - 3)}</span>
      {/if}
    </div>
    <div class="cell actions" role="gridcell">
      <button
        type="button"
        class="btn icon ghost"
        tabindex="-1"
        aria-haspopup="menu"
        aria-label={t('list.actionsFor', { name: item.name })}
        onclick={(e) => {
          e.stopPropagation();
          onMenu(e.currentTarget);
        }}
      >
        <Icon name="more" />
      </button>
    </div>
  {/if}
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 100%;
    padding: 0 12px 0 8px;
    border-bottom: 1px solid color-mix(in srgb, var(--border) 60%, transparent);
    cursor: default;
    transition: background-color var(--m-micro) ease-out;
  }
  .row:hover {
    background: var(--surface-2);
  }
  .row.selected {
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .row.active {
    box-shadow: inset 3px 0 0 var(--accent);
  }
  .cell {
    display: flex;
    align-items: center;
  }
  .check {
    justify-content: center;
    width: 24px;
  }
  .check input {
    width: 16px;
    height: 16px;
    accent-color: var(--accent);
  }
  .main {
    flex: 1;
    gap: 12px;
    min-width: 0;
  }
  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 12px;
    color: var(--text-3);
  }
  .tags {
    gap: 4px;
    max-width: 40%;
    overflow: hidden;
  }
  .tag,
  .more {
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--surface-3);
    color: var(--text-2);
    font-size: 12px;
    white-space: nowrap;
  }
  .skeleton {
    display: inline-block;
    border-radius: var(--radius-s);
    background: var(--surface-2);
  }
  .skeleton.thumb {
    width: 36px;
    height: 36px;
  }
  .skeleton.text {
    width: 40%;
    height: 12px;
  }
  @media (max-width: 760px) {
    .tags {
      display: none;
    }
  }
</style>
