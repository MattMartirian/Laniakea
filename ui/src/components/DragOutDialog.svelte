<script lang="ts">
  /** Warns that files of a protected zone dragged out of the app will be readable outside it. */
  import { t } from '../lib/i18n/index.svelte';
  import { dialogs } from '../lib/state/dialogs.svelte';
  import { settings } from '../lib/state/settings.svelte';

  let dialog = $state<HTMLDialogElement>();
  let dontWarn = $state(false);

  const request = $derived(dialogs.draggingOut);

  $effect(() => {
    if (!dialog) return;
    if (!request) {
      dialog.close();
      return;
    }
    dontWarn = false;
    if (!dialog.open) dialog.showModal();
  });

  function submit(event: SubmitEvent): void {
    event.preventDefault();
    const accepted = request;
    if (dontWarn) settings.setWarnOnDragOut(false);
    dialog?.close();
    accepted?.confirm();
  }
</script>

<dialog bind:this={dialog} class="panel-dialog" aria-labelledby="drag-out-title" onclose={() => (dialogs.draggingOut = null)}>
  {#if request}
    <form onsubmit={submit}>
      <h2 id="drag-out-title">{t('dragOut.title', { count: request.count })}</h2>
      <p>{t('dragOut.body', { count: request.count })}</p>
      <label class="check">
        <input type="checkbox" bind:checked={dontWarn} />
        {t('dragOut.dontWarn')}
      </label>
      <div class="footer">
        <button class="btn" type="button" onclick={() => dialog?.close()}>{t('common.cancel')}</button>
        <button class="btn primary" type="submit">{t('dragOut.submit')}</button>
      </div>
    </form>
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
