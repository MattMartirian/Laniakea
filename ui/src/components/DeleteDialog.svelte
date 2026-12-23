<script lang="ts">
  /**
   * Confirms sending something to the trash. With "Don't ask again" ticked,
   * the delete runs and a second step says where to turn the question back on.
   */
  import { t } from '../lib/i18n/index.svelte';
  import { dialogs } from '../lib/state/dialogs.svelte';
  import { settings } from '../lib/state/settings.svelte';

  let dialog = $state<HTMLDialogElement>();
  let dontAsk = $state(false);
  let step = $state<'ask' | 'notice'>('ask');

  const request = $derived(dialogs.deleting);

  $effect(() => {
    if (!request || !dialog) return;
    dontAsk = false;
    step = 'ask';
    if (!dialog.open) dialog.showModal();
  });

  function close(): void {
    dialog?.close();
  }

  function submit(event: SubmitEvent): void {
    event.preventDefault();
    if (!request) return;
    request.confirm();
    if (dontAsk && !request.forever) {
      settings.setAskBeforeDelete(false);
      step = 'notice';
    } else {
      close();
    }
  }
</script>

<dialog
  bind:this={dialog}
  class="panel-dialog"
  aria-labelledby="delete-title"
  onclose={() => (dialogs.deleting = null)}
>
  {#if request && step === 'ask'}
    <form onsubmit={submit}>
      {#if request.forever}
        <h2 id="delete-title">{t(request.folder ? 'delete.foreverFolderTitle' : 'delete.foreverTitle')}</h2>
        <p>
          {request.forever === 'mixed'
            ? t('delete.foreverMixed')
            : t(request.folder ? 'delete.foreverFolderBody' : 'delete.foreverBody', { name: request.subject })}
        </p>
        <div class="footer">
          <button class="btn" type="button" onclick={close}>{t('common.cancel')}</button>
          <button class="btn danger" type="submit">{t('delete.foreverSubmit')}</button>
        </div>
      {:else}
        <h2 id="delete-title">{t(request.folder ? 'delete.folderTitle' : 'delete.title')}</h2>
        <p>{t(request.folder ? 'delete.folderBody' : 'delete.body', { name: request.subject })}</p>
        <label class="check">
          <input type="checkbox" bind:checked={dontAsk} />
          {t('delete.dontAsk')}
        </label>
        <div class="footer">
          <button class="btn" type="button" onclick={close}>{t('common.cancel')}</button>
          <button class="btn danger" type="submit">{t('delete.submit')}</button>
        </div>
      {/if}
    </form>
  {:else if request}
    <h2 id="delete-title">{t('delete.noticeTitle')}</h2>
    <p>{t('delete.notice')}</p>
    <div class="footer">
      <button class="btn primary" type="button" onclick={close}>{t('common.ok')}</button>
    </div>
  {/if}
</dialog>

<style>
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text-2);
    cursor: pointer;
  }
</style>
