<script lang="ts">
  /**
   * Picks the destination folder for moving items or a folder: Public, or any zone that is open. A move between zones
   * runs in the background; when it would take a lot of room, does not fit, or has files that cannot go, this says so
   * before starting.
   */
  import ErrorText from './ErrorText.svelte';
  import TransferReview from './TransferReview.svelte';
  import type { FolderNode, TransferCheck } from '../lib/api/types';
  import { formatSize } from '../lib/format';
  import { t } from '../lib/i18n/index.svelte';
  import { checkedMove, errorText, folderLabel, startMove } from '../lib/library-actions';
  import { dialogs } from '../lib/state/dialogs.svelte';
  import { library } from '../lib/state/library.svelte';

  let dialog = $state<HTMLDialogElement>();
  let target = $state('');
  let busy = $state(false);
  let error = $state('');
  /** What has to be said before starting, and where it was going; null while the user is still choosing. */
  let review = $state.raw<{ folder: FolderNode; check: TransferCheck } | null>(null);

  const request = $derived(dialogs.moving);
  const count = $derived(request ? request.what.itemIds.length + request.what.folderIds.length : 0);

  /**
   * Folders you can move into (Public and any open zone) in tree order, with their depth for indentation. A folder
   * cannot go into itself nor into what it holds.
   */
  const choices = $derived.by(() => {
    const out: { folder: FolderNode; depth: number }[] = [];
    const walk = (nodes: FolderNode[], depth: number) => {
      for (const folder of nodes) {
        if (folder.locked || request?.what.folderIds.includes(folder.id)) continue;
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
    review = request.into ?? null;
    if (!dialog.open) dialog.showModal();
  });

  function close(): void {
    if (!busy) dialog?.close();
  }

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (!request || busy) return;
    const folder = review?.folder ?? library.find(target);
    if (!folder) return;
    busy = true;
    error = '';
    try {
      const check = review ? null : await checkedMove(request.what, folder, request.name);
      if (review) await startMove(request.what, folder, request.name, review.check.blockedCount > 0);
      busy = false;
      if (check) review = { folder, check };
      else dialog?.close();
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
      {#if review}
        <TransferReview
          check={review.check}
          folder={folderLabel(review.folder)}
          leaveOut={t('move.review.leaveOut')}
          big={t('import.review.bigMove', { needed: formatSize(review.check.needed) })}
        />
      {:else}
        <p>{request.name ? t('move.bodyNamed', { name: request.name }) : t('move.body', { count })}</p>
        <fieldset class="folders" disabled={busy}>
          <legend class="visually-hidden">{t('move.title')}</legend>
          {#each choices as { folder, depth } (folder.id)}
            <label class="folder" style:--depth={depth}>
              <input type="radio" name="move-target" value={folder.id} bind:group={target} />
              <span>{folderLabel(folder)}</span>
            </label>
          {/each}
        </fieldset>
      {/if}
      <ErrorText text={error} reserve />
      <div class="footer">
        <button class="btn" type="button" disabled={busy} onclick={close}>{t('common.cancel')}</button>
        {#if !review || review.check.missing === 0}
          <button class="btn primary" type="submit" disabled={busy || (!review && target === '')}>
            {t(review?.check.blockedCount ? 'move.review.without' : 'move.submit')}
          </button>
        {/if}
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
