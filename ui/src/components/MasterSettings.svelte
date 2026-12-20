<script lang="ts">
  /** Create or remove the master password. Weak passwords only get a warning. */
  import PasswordForm from './PasswordForm.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { passwordStrength } from '../lib/password-strength';
  import { library } from '../lib/state/library.svelte';
  import { toasts } from '../lib/state/toasts.svelte';

  let password = $state('');
  let confirm = $state('');
  let error = $state('');
  let busy = $state(false);

  const strength = $derived(password === '' ? null : passwordStrength(password));

  async function create(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (password !== confirm) {
      error = t('master.mismatch');
      return;
    }
    busy = true;
    const result = await library.setMaster(password);
    busy = false;
    password = '';
    confirm = '';
    error = result === 'ok' ? '' : t('master.zonesLocked');
    if (result === 'ok') toasts.show(t('master.created'));
  }

  async function remove(current: string): Promise<boolean> {
    const ok = await library.removeMaster(current);
    if (ok) toasts.show(t('master.removed'));
    return ok;
  }
</script>

<section class="section" aria-labelledby="master-settings">
  <h3 id="master-settings">{t('master.title')}</h3>
  <p class="hint">{t('master.explain')}</p>

  {#if library.hasMaster}
    <p class="status">{t('master.isSet')}</p>
    <PasswordForm
      id="master-remove"
      label={t('master.removeLabel')}
      errorText={t('unlock.wrong')}
      onSubmit={remove}
    />
  {:else}
    {#if !library.allZonesOpen}
      <p class="note">{t('master.zonesLocked')}</p>
    {/if}
    <form class="form" onsubmit={create}>
      <label>
        <span>{t('master.new')}</span>
        <input
          class="input"
          type="password"
          autocomplete="new-password"
          spellcheck="false"
          disabled={!library.allZonesOpen || busy}
          aria-describedby="master-strength"
          bind:value={password}
        />
      </label>
      <p id="master-strength" class={['strength', strength]} aria-live="polite">
        {#if strength}
          <span class="bar"><span></span></span>
          {t(`master.strength.${strength}`)}
        {/if}
      </p>
      <label>
        <span>{t('master.confirm')}</span>
        <input
          class="input"
          type="password"
          autocomplete="new-password"
          spellcheck="false"
          disabled={!library.allZonesOpen || busy}
          bind:value={confirm}
        />
      </label>
      <p class="error" role="alert">{error}</p>
      <button
        class="btn primary"
        type="submit"
        disabled={!library.allZonesOpen || busy || password === '' || confirm === ''}
      >
        {t('master.create')}
      </button>
    </form>
  {/if}
</section>

<style>
  h3 {
    margin: 0 0 4px;
    font-size: 15px;
  }
  .hint,
  .note,
  .status {
    margin: 0 0 10px;
    color: var(--text-2);
  }
  .note {
    color: var(--warning);
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: 6px;
    align-items: flex-start;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    width: 100%;
  }
  .strength {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 1.4em;
    margin: 0;
    font-size: 12px;
  }
  .bar {
    width: 90px;
    height: 6px;
    border-radius: 3px;
    background: var(--surface-3);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    transition: width var(--m-micro) ease-out;
  }
  .weak {
    color: var(--danger);
  }
  .weak .bar span {
    width: 33%;
    background: var(--danger);
  }
  .fair {
    color: var(--warning);
  }
  .fair .bar span {
    width: 66%;
    background: var(--warning);
  }
  .strong {
    color: var(--text-2);
  }
  .strong .bar span {
    width: 100%;
    background: var(--accent);
  }
  .error {
    min-height: 1.4em;
    margin: 0;
    color: var(--danger);
  }
</style>
