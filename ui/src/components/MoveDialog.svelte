<script lang="ts">
  /** Picks the destination folder for moving items: Public, or any zone that is open. */
  import ErrorText from './ErrorText.svelte';
  import { api } from '../lib/api';
  import type { FolderNode } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { announceMove, errorText, folderLabel } from '../lib/library-actions';
  import { dialogs } from '../lib/state/dialogs.svelte';
  import { library } from '../lib/state/library.svelte';

  let dialog = $state<HTMLDialogElement>();
  let target = $state('');
  let busy = $state(false);
  let error = $state('');

  const request = $derived(dialogs.moving);

  /** Folders you can move into (Public and any open zone) in tree order, with their depth for indentation. */
  const choices = $derived.by(() => {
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
    if (!request || !dialog) return;
    target = '';
    busy = false;
    error = '';
    if (!dialog.open) dialog.showModal();
  });

  function close(): void {
    if (!busy) dialog?.close();
  }

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (!request || busy || target === '') return;
    busy = true;
    error = '';
    try {
      const result = await api.moveItems(request.ids, target);
      busy = false;
      dialog?.close();
      announceMove(result, request.ids.length);
      await library.refresh();
    } catch (err) {
      busy = false;
      error = errorText(err);
    }
  }
</script>

<dialog
  bind:this={dialog}
  class="panel-dialog"
  aria-labelledby="move-title"
  oncancel={(e) => busy && e.preventDefault()}
  onclose={() => (dialogs.moving = null)}
>
  {#if request}
    <form onsubmit={submit}>
      <h2 id="move-title">{t('move.title')}</h2>
      <p>{t('move.body', { count: request.ids.length })}</p>
      <fieldset class="folders" disabled={busy}>
        <legend class="visually-hidden">{t('move.title')}</legend>
        {#each choices as { folder, depth } (folder.id)}
          <label class="folder" style:--depth={depth}>
            <input type="radio" name="move-target" value={folder.id} bind:group={target} />
            <span>{folderLabel(folder)}</span>
          </label>
        {/each}
      </fieldset>
      <ErrorText text={error} reserve />
      <div class="footer">
        <button class="btn" type="button" disabled={busy} onclick={close}>{t('common.cancel')}</button>
        <button class="btn primary" type="submit" disabled={busy || target === ''}>
          {t('move.submit')}
        </button>
      </div>
    </form>
  {/if}
</dialog>

<style>
  .folders {
    display: flex;
    flex-direction: column;
    max-height: min(50vh, 360px);
    margin: 0;
    padding: 4px;
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
  }
  .folder {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 6px 8px 6px calc(8px + var(--depth) * 18px);
    border-radius: var(--radius-s);
    cursor: pointer;
  }
  .folder:hover {
    background: var(--surface-2);
  }
  .folder:has(input:checked) {
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
</style>
