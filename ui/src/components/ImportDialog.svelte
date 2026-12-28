<script lang="ts">
  /**
   * Confirms an import and asks what happens to the originals. "Remove the
   * original" is always asked, never assumed (GDD 5.6). The import itself
   * runs in the background, so the dialog closes as soon as it starts. When it
   * would take a lot of room, does not fit, or holds files that cannot come,
   * it says so before starting.
   */
  import ErrorText from './ErrorText.svelte';
  import { api } from '../lib/api';
  import { ApiError, type ImportCheck, type ImportMode } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { formatSize } from '../lib/format';
  import { BIG_IMPORT, errorText, needsReview, startImport } from '../lib/library-actions';
  import { dialogs } from '../lib/state/dialogs.svelte';
  import { library } from '../lib/state/library.svelte';

  let dialog = $state<HTMLDialogElement>();
  let mode = $state<ImportMode>('copy');
  let busy = $state(false);
  let error = $state('');
  /** What has to be said before starting; null while the user is still choosing. */
  let review = $state<ImportCheck | null>(null);

  const request = $derived(dialogs.importing);
  const count = $derived(request?.paths.length ?? 0);

  $effect(() => {
    if (!request || !dialog) return;
    mode = 'copy';
    busy = false;
    error = '';
    review = request.check ?? null;
    if (!dialog.open) dialog.showModal();
  });

  function close(): void {
    if (!busy) dialog?.close();
  }

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (!request || busy) return;
    busy = true;
    error = '';
    try {
      const folder = library.find(request.folderId);
      if (!folder) throw new ApiError('not_found');
      if (!review) {
        const check = await api.checkImport(folder.id, request.paths, mode);
        if (needsReview(check)) {
          review = check;
          busy = false;
          return;
        }
      }
      await startImport(folder, request.paths, mode, (review?.blockedCount ?? 0) > 0);
      busy = false;
      dialog?.close();
    } catch (err) {
      busy = false;
      error = errorText(err);
    }
  }
</script>

<dialog
  bind:this={dialog}
  class="panel-dialog"
  aria-labelledby="import-title"
  oncancel={(e) => busy && e.preventDefault()}
  onclose={() => (dialogs.importing = null)}
>
  {#if request}
    <form onsubmit={submit}>
      <h2 id="import-title">{t('import.title')}</h2>
      {#if review}
        <div class="review" role="status">
          {#if review.missing > 0}
            <p>{t('import.review.missing', { needed: formatSize(review.needed), missing: formatSize(review.missing) })}</p>
          {:else}
            {#if review.blockedCount > 0}
              <p>{t('import.review.blocked', { count: review.blockedCount, folder: request.folderLabel })}</p>
              <ul>
                {#each review.blocked as name, at (at)}<li>{name}</li>{/each}
                {#if review.blockedCount > review.blocked.length}
                  <li class="more">{t('import.review.more', { count: review.blockedCount - review.blocked.length })}</li>
                {/if}
              </ul>
              <p>{t('import.review.leaveOut')}</p>
            {/if}
            {#if review.needed > BIG_IMPORT}
              <p>{t(mode === 'move' ? 'import.review.bigMove' : 'import.review.big', { needed: formatSize(review.needed) })}</p>
            {/if}
          {/if}
        </div>
      {:else}
        <p>{t('import.body', { count, folder: request.folderLabel })}</p>
        <fieldset class="choices" disabled={busy}>
          <legend class="visually-hidden">{t('import.originals')}</legend>
          <label class="choice">
            <input type="radio" name="import-mode" value="copy" bind:group={mode} />
            <span>
              <strong>{t('import.copy')}</strong>
              <small>{t('import.copyHint')}</small>
            </span>
          </label>
          <label class="choice">
            <input type="radio" name="import-mode" value="move" bind:group={mode} />
            <span>
              <strong>{t('import.move')}</strong>
              <small>{t('import.moveHint')}</small>
            </span>
          </label>
        </fieldset>
      {/if}
      <ErrorText text={error} reserve />
      <div class="footer">
        <button class="btn" type="button" disabled={busy} onclick={close}>{t('common.cancel')}</button>
        {#if !review || review.missing === 0}
          <button class="btn primary" type="submit" disabled={busy}>
            {t(busy ? 'import.busy' : review?.blockedCount ? 'import.review.without' : 'import.submit')}
          </button>
        {/if}
      </div>
    </form>
  {/if}
</dialog>

<style>
  .choices {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .review ul {
    max-height: 160px;
    margin: 8px 0;
    padding-left: 20px;
    overflow-y: auto;
    overflow-wrap: anywhere;
  }
  .review .more {
    color: var(--text-2);
  }
  .choice {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    cursor: pointer;
  }
  .choice:has(input:checked) {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 8%, transparent);
  }
  .choice input {
    margin-top: 3px;
  }
  .choice span {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .choice small {
    color: var(--text-2);
  }
</style>
