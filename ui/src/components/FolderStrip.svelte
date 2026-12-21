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
  }: {
    folders: FolderNode[];
    onOpen: (folder: FolderNode) => void;
    onContext: (event: MouseEvent, folder: FolderNode) => void;
  } = $props();

  function label(folder: FolderNode): string {
    return folder.zoneRoot ? t(`zone.${folder.zone}`) : folder.name;
  }
</script>

{#if folders.length > 0}
  <ul class="strip" aria-label={t('list.subfolders')}>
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
