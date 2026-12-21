<script lang="ts">
  /**
   * Confirms an import and asks what happens to the originals. "Remove the
   * original" is always asked, never assumed (GDD 5.6).
   */
  import { api } from '../lib/api';
  import type { ImportMode } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { errorText } from '../lib/library-actions';
  import { dialogs } from '../lib/state/dialogs.svelte';
  import { library } from '../lib/state/library.svelte';
  import { toasts } from '../lib/state/toasts.svelte';

  let dialog = $state<HTMLDialogElement>();
  let mode = $state<ImportMode>('copy');
  let busy = $state(false);
  let error = $state('');

  const request = $derived(dialogs.importing);
  const count = $derived(request?.paths.length ?? 0);

  $effect(() => {
    if (!request || !dialog) return;
    mode = 'copy';
    busy = false;
    error = '';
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
      const report = await api.importFiles(request.folderId, request.paths, mode);
      busy = false;
      dialog?.close();
      toasts.show(t('import.done', { count: report.imported, total: count }));
      if (report.skipped > 0) toasts.show(t('import.skipped', { count: report.skipped }));
      if (report.failed > 0) toasts.show(t('import.failed', { count: report.failed }));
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
  aria-labelledby="import-title"
  oncancel={(e) => busy && e.preventDefault()}
  onclose={() => (dialogs.importing = null)}
>
  {#if request}
    <form onsubmit={submit}>
      <h2 id="import-title">{t('import.title')}</h2>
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
      <p class="error" role="alert">{error}</p>
      <div class="footer">
        <button class="btn" type="button" disabled={busy} onclick={close}>{t('common.cancel')}</button>
        <button class="btn primary" type="submit" disabled={busy}>
          {busy ? t('import.busy') : t('import.submit')}
        </button>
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
