<script lang="ts">
  /** Asks for a folder name (new folder, rename) and shows why one is refused. */
  import ErrorText from './ErrorText.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { errorText } from '../lib/library-actions';
  import { dialogs } from '../lib/state/dialogs.svelte';

  let dialog = $state<HTMLDialogElement>();
  let input = $state<HTMLInputElement>();
  let name = $state('');
  let error = $state('');
  let busy = $state(false);

  const request = $derived(dialogs.name);

  $effect(() => {
    if (!request || !dialog) return;
    name = request.initial;
    error = '';
    busy = false;
    if (!dialog.open) dialog.showModal();
    queueMicrotask(() => input?.select());
  });

  function close(): void {
    dialog?.close();
  }

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (!request || busy || (name.trim() === '' && !request.allowEmpty)) return;
    busy = true;
    error = '';
    try {
      await request.submit(name);
      close();
    } catch (err) {
      error = errorText(err);
      input?.focus();
    } finally {
      busy = false;
    }
  }
</script>

<dialog
  bind:this={dialog}
  class="panel-dialog"
  aria-labelledby="name-dialog-title"
  onclose={() => (dialogs.name = null)}
>
  {#if request}
    <form onsubmit={submit}>
      <h2 id="name-dialog-title">{request.title}</h2>
      <label class="label" for="name-dialog-input">{request.label ?? t('folder.nameLabel')}</label>
      <input
        bind:this={input}
        id="name-dialog-input"
        class="input"
        type="text"
        autocomplete="off"
        spellcheck="false"
        maxlength="200"
        disabled={busy}
        aria-invalid={error !== ''}
        aria-describedby="name-dialog-error"
        bind:value={name}
      />
      {#if request.hint}<small class="hint">{request.hint}</small>{/if}
      <ErrorText id="name-dialog-error" text={error} reserve />
      <div class="footer">
        <button class="btn" type="button" onclick={close}>{t('common.cancel')}</button>
        <button class="btn primary" type="submit" disabled={busy || (name.trim() === '' && !request.allowEmpty)}>
          {request.submitLabel}
        </button>
      </div>
    </form>
  {/if}
</dialog>

<style>
  .label {
    display: block;
    margin: 12px 0 6px;
    font-weight: 600;
  }
</style>
