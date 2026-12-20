<script lang="ts">
  /**
   * "Show hidden folder" prompt. It is always available and looks, waits and
   * fails exactly the same whether or not a hidden zone exists (INV-S6, V-07).
   */
  import PasswordForm from './PasswordForm.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { library } from '../lib/state/library.svelte';

  let dialog = $state<HTMLDialogElement>();
  let session = $state(0);

  export function open(): void {
    session++; // fresh form every time
    dialog?.showModal();
  }

  async function reveal(password: string): Promise<boolean> {
    const ok = await library.revealHidden(password);
    if (ok) dialog?.close();
    return ok;
  }
</script>

<dialog bind:this={dialog} class="dialog" aria-labelledby="hidden-title">
  <h2 id="hidden-title">{t('hidden.title')}</h2>
  <p>{t('hidden.body')}</p>
  {#key session}
    <PasswordForm
      id="hidden-password"
      label={t('unlock.password')}
      errorText={t('hidden.wrong')}
      autofocus
      onSubmit={reveal}
    />
  {/key}
  <div class="footer">
    <button class="btn" type="button" onclick={() => dialog?.close()}>{t('common.cancel')}</button>
  </div>
</dialog>

<style>
  .dialog {
    width: min(440px, calc(100vw - 32px));
    padding: 24px;
    color: var(--text);
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
  }
  .dialog::backdrop {
    background: rgb(0 0 0 / 0.55);
  }
  h2 {
    margin: 0 0 6px;
    font-size: 18px;
  }
  p {
    margin: 0 0 16px;
    color: var(--text-2);
  }
  .footer {
    display: flex;
    justify-content: flex-end;
  }
</style>
