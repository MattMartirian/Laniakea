<script lang="ts">
  /** "Unlock everything" with the master password (GDD 5.3). */
  import PasswordForm from './PasswordForm.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { library } from '../lib/state/library.svelte';

  let { onOpenSettings }: { onOpenSettings: () => void } = $props();

  let dialog = $state<HTMLDialogElement>();
  let session = $state(0);

  export function open(): void {
    session++;
    dialog?.showModal();
  }

  async function unlock(password: string): Promise<boolean> {
    const ok = await library.unlockWithMaster(password);
    if (ok) dialog?.close();
    return ok;
  }
</script>

<dialog bind:this={dialog} class="dialog" aria-labelledby="master-title">
  <h2 id="master-title">{t('master.unlockTitle')}</h2>
  {#if library.hasMaster}
    <p>{t('master.unlockBody')}</p>
    {#key session}
      <PasswordForm
        id="master-password"
        label={t('master.password')}
        errorText={t('unlock.wrong')}
        autofocus
        onSubmit={unlock}
      />
    {/key}
  {:else}
    <p>{t('master.notSet')}</p>
  {/if}
  <div class="footer">
    {#if !library.hasMaster}
      <button
        class="btn"
        type="button"
        onclick={() => {
          dialog?.close();
          onOpenSettings();
        }}
      >
        {t('settings.open')}
      </button>
    {/if}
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
    gap: 8px;
  }
</style>
