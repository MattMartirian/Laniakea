<script lang="ts">
  /**
   * Picks the image to compare with: the folders on the left (Public and the zones that are open; a locked one is
   * not offered), the images of the chosen folder on the right. Nothing here changes anything in the library.
   */
  import ErrorText from './ErrorText.svelte';
  import Preview from './Preview.svelte';
  import { api } from '../lib/api';
  import type { FolderNode, Item } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { errorText, folderLabel } from '../lib/library-actions';
  import { library } from '../lib/state/library.svelte';

  let {
    startFolder,
    exclude,
    onpick,
    onclose,
  }: {
    /** The folder to show first: the one the main image is in. */
    startFolder: string;
    /** The main image, which cannot be compared with itself. */
    exclude: string;
    onpick: (item: Item) => void;
    onclose: () => void;
  } = $props();

  let dialog = $state<HTMLDialogElement>();
  let folderId = $state('');
  let items = $state<Item[]>([]);
  let loading = $state(false);
  let error = $state('');

  /** Folders in tree order with their depth, locked ones left out. */
  const folders = $derived.by(() => {
    const out: { folder: FolderNode; depth: number }[] = [];
    const walk = (nodes: FolderNode[], depth: number) => {
      for (const folder of nodes) {
        if (folder.locked) continue;
        out.push({ folder, depth });
        walk(folder.children, depth + 1);
      }
    };
    walk(library.tree, 0);
    return out;
  });

  $effect(() => {
    if (dialog && !dialog.open) {
      folderId = folders.some((f) => f.folder.id === startFolder) ? startFolder : (folders[0]?.folder.id ?? '');
      dialog.showModal();
    }
  });

  $effect(() => {
    const id = folderId;
    if (!id) return;
    let alive = true;
    loading = true;
    error = '';
    api
      .listItems({ folderId: id, text: '', tags: [], sort: 'name' }, 0, 300)
      .then((page) => {
        if (!alive) return;
        items = page.items.filter((i) => i.kind === 'image' && i.id !== exclude && !i.missing);
        loading = false;
      })
      .catch((err) => {
        if (!alive) return;
        error = errorText(err);
        items = [];
        loading = false;
      });
    return () => {
      alive = false;
    };
  });
</script>

<!-- The viewer under this dialog closes on Escape: what is pressed here must stay here. -->
<dialog
  bind:this={dialog}
  class="panel-dialog picker"
  aria-labelledby="compare-title"
  onclose={onclose}
  onkeydown={(e) => e.stopPropagation()}
>
  <h2 id="compare-title">{t('compare.title')}</h2>
  <p>{t('compare.body')}</p>
  <div class="body">
    <nav class="folders" aria-label={t('compare.folders')}>
      {#each folders as { folder, depth } (folder.id)}
        <button
          type="button"
          class={['folder', { on: folder.id === folderId }]}
          style:--depth={depth}
          aria-current={folder.id === folderId}
          onclick={() => (folderId = folder.id)}
        >
          {folderLabel(folder)}
        </button>
      {/each}
    </nav>
    <div class="items" aria-busy={loading}>
      <ErrorText text={error} />
      {#if !error && !loading && items.length === 0}
        <p class="empty">{t('compare.empty')}</p>
      {/if}
      <ul>
        {#each items as item (item.id)}
          <li>
            <button type="button" class="pick" title={item.title} onclick={() => onpick(item)}>
              <span class="thumb"><Preview {item} still /></span>
              <span class="name">{item.title}</span>
            </button>
          </li>
        {/each}
      </ul>
    </div>
  </div>
  <div class="footer">
    <button class="btn" type="button" onclick={() => dialog?.close()}>{t('common.cancel')}</button>
  </div>
</dialog>

<style>
  .picker {
    width: min(760px, calc(100vw - 32px));
  }
  .body {
    display: grid;
    grid-template-columns: 200px 1fr;
    gap: 12px;
    height: min(52vh, 420px);
  }
  .folders,
  .items {
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
  }
  .folders {
    display: flex;
    flex-direction: column;
    padding: 4px;
  }
  .folder {
    padding: 6px 8px 6px calc(8px + var(--depth) * 14px);
    border: 0;
    border-radius: var(--radius-s);
    background: none;
    font: inherit;
    text-align: left;
    color: inherit;
    cursor: pointer;
  }
  .folder:hover {
    background: var(--surface-2);
  }
  .folder.on {
    background: color-mix(in srgb, var(--accent) 16%, transparent);
  }
  .items {
    padding: 8px;
  }
  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(112px, 1fr));
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .pick {
    display: flex;
    flex-direction: column;
    gap: 4px;
    width: 100%;
    padding: 4px;
    border: 1px solid transparent;
    border-radius: var(--radius-s);
    background: none;
    font: inherit;
    font-size: 12.5px;
    text-align: left;
    color: inherit;
    cursor: pointer;
  }
  .pick:hover,
  .pick:focus-visible {
    border-color: var(--accent);
    background: var(--surface-2);
  }
  .thumb {
    position: relative;
    display: block;
    aspect-ratio: 1;
    overflow: hidden;
    border-radius: var(--radius-s);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .empty {
    margin: 8px;
  }
</style>
