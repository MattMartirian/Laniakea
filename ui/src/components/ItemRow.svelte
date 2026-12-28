<script lang="ts">
  import Icon from './Icon.svelte';
  import Preview from './Preview.svelte';
  import Thumb from './Thumb.svelte';
  import type { FolderNode, Item } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { folderLabel, itemLabel, protectionBadge } from '../lib/library-actions';
  import { library } from '../lib/state/library.svelte';
  import { settings } from '../lib/state/settings.svelte';
  import { tip } from '../lib/tooltip';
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
    compact = false,
    onToggle,
    onMenu,
  }: {
    data: RowData;
    index: number;
    active: boolean;
    selected: boolean;
    /** Headlines view: one line, no thumbnail. */
    compact?: boolean;
    onToggle: (event: MouseEvent) => void;
    onMenu: (button: HTMLElement) => void;
  } = $props();

  function itemMeta(item: Item): string {
    const parts = [item.source ?? item.name, formatDate(item.modified)];
    if (!compact) parts.push(formatSize(item.size));
    return parts.join(' · ');
  }
</script>

<div
  id={`row-${index}`}
  class={['row', { active, selected, compact }]}
  role="row"
  aria-rowindex={index + 1}
  aria-selected={data.type === 'item' ? selected : undefined}
>
  {#if data.type === 'loading'}
    <div class="cell check" role="gridcell"></div>
    <div class="cell main" role="gridcell">
      {#if !compact}<span class="skeleton thumb"></span>{/if}
      <span class="skeleton text"></span>
      <span class="visually-hidden">{t('list.loading')}</span>
    </div>
  {:else if data.type === 'folder'}
    <div class="cell check" role="gridcell"></div>
    <div class="cell main" role="gridcell">
      {#if compact}<Icon name="folder" size={16} />{:else}<Thumb kind="folder" />{/if}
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
        aria-label={t('list.select', { name: itemLabel(item) })}
        onclick={(e) => {
          e.stopPropagation();
          onToggle(e);
        }}
      />
    </div>
    <div class="cell main" role="gridcell">
      {#if compact}
        <Icon name={item.locked ? 'lock' : item.kind} size={16} />
      {:else}
        <span class="thumb"><Preview {item} iconSize={16} /></span>
      {/if}
      <span class="text">
        {const badge = $derived(protectionBadge(item))}
        <span class="name">
          {itemLabel(item)}
          {#if badge && !item.locked}
            <span class="zone" role="img" aria-label={badge} {@attach tip(badge)}><Icon name="unlock" size={15} /></span>
          {/if}
        </span>
        <span class="meta">
          {#if item.locked}
            <Icon name="lock" size={12} />
            {t('vault.file.locked')}
          {:else}
            {itemMeta(item)}
          {/if}
        </span>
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
        aria-label={t('list.actionsFor', { name: itemLabel(item) })}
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
    user-select: none;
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
    color: var(--text-2);
  }
  .thumb {
    flex: none;
    width: 36px;
    height: 36px;
    overflow: hidden;
    border-radius: var(--radius-s);
  }
  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .compact .text {
    flex-direction: row;
    align-items: baseline;
    gap: 12px;
  }
  .zone {
    display: inline-flex;
    margin-left: 6px;
    color: var(--accent);
    vertical-align: middle;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text);
  }
  .meta {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 12px;
    color: var(--text-3);
    white-space: nowrap;
  }
  .tags {
    gap: 4px;
    max-width: 40%;
    overflow: hidden;
  }
  .compact .tags {
    display: none;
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
