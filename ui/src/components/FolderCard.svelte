<script lang="ts">
  /** A subfolder among the cards of the masonry and cards views. */
  import Icon from './Icon.svelte';
  import type { FolderNode } from '../lib/api/types';
  import { formatCount } from '../lib/format';
  import { t } from '../lib/i18n/index.svelte';
  import { folderLabel } from '../lib/library-actions';

  let {
    folder,
    index,
    active,
  }: {
    folder: FolderNode;
    index: number;
    active: boolean;
  } = $props();

  const name = $derived(folderLabel(folder));
</script>

<div
  id={`row-${index}`}
  class={['folder', { active }]}
  role="option"
  aria-selected="false"
  aria-label={`${t('list.folder')}: ${name}${folder.locked ? `, ${t('tree.locked')}` : ''}`}
  title={name}
  data-drop-folder={!folder.locked ? folder.id : undefined}
>
  <span class="icon"><Icon name={folder.locked ? 'lock' : folder.vault ? 'unlock' : 'folder'} size={32} /></span>
  <span class="caption">
    <span class="name">{name}</span>
    {#if !folder.locked && folder.count !== undefined && folder.count > 0}
      <span class="count">{formatCount(folder.count)}</span>
    {/if}
  </span>
</div>

<style>
  .folder {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 100%;
    padding: 8px 12px;
    background: var(--surface-1);
    border-radius: var(--radius-s);
    color: var(--text);
    cursor: pointer;
    transition: background-color var(--m-micro) ease-out;
  }
  .folder:hover {
    background: var(--surface-2);
  }
  .folder.active {
    outline: 2px solid var(--focus);
    outline-offset: 1px;
  }
  .icon {
    display: inline-flex;
    color: var(--accent);
  }
  .caption {
    display: flex;
    align-items: baseline;
    gap: 8px;
    max-width: 100%;
    font-size: 14px;
    font-weight: 500;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    font-size: 12px;
    color: var(--text-3);
    font-variant-numeric: tabular-nums;
  }
</style>
