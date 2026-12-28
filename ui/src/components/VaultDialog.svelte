<script lang="ts">
  /**
   * Gives a folder or a file a password of its own, changes it or takes it away. Giving it and taking it away move the
   * files, in the background: when that does not fit, or some cannot go, this says so before starting.
   */
  import { tick } from 'svelte';
  import ErrorText from './ErrorText.svelte';
  import StrengthMeter from './StrengthMeter.svelte';
  import Switch from './Switch.svelte';
  import TransferReview from './TransferReview.svelte';
  import { api } from '../lib/api';
  import type { TransferCheck } from '../lib/api/types';
  import { formatSize } from '../lib/format';
  import { t } from '../lib/i18n/index.svelte';
  import { errorText, needsReview, protect, unprotect, vaultText } from '../lib/library-actions';
  import { dialogs } from '../lib/state/dialogs.svelte';
  import { toasts } from '../lib/state/toasts.svelte';

  let dialog = $state<HTMLDialogElement>();
  let first = $state<HTMLInputElement>();
  let last = $state<HTMLInputElement>();
  let current = $state('');
  let next = $state('');
  let repeat = $state('');
  let master = $state('');
  let hideName = $state(false);
  let hideTags = $state(false);
  let busy = $state(false);
  let error = $state('');
  /** What has to be said before starting; null while there is nothing to say. */
  let review = $state.raw<TransferCheck | null>(null);

  const request = $derived(dialogs.vault);
  const mode = $derived(request?.mode ?? 'set');
  const name = $derived(request?.target.name ?? '');
  const filled = $derived(mode === 'remove' || (next !== '' && repeat !== '' && (mode === 'set' ? master : current) !== ''));

  function clear(): void {
    current = next = repeat = master = '';
    error = '';
    review = null;
    busy = false;
  }

  $effect(() => {
    if (!dialog) return;
    if (!request) {
      dialog.close();
      return;
    }
    clear();
    hideName = hideTags = false;
    if (!dialog.open) dialog.showModal();
    queueMicrotask(() => first?.focus());
  });

  /** No password stays behind in the page once this closes. */
  function closed(): void {
    clear();
    dialogs.vault = null;
  }

  /** True when it started or is done; false when there is something to read or correct first. */
  async function act(): Promise<boolean> {
    if (!request) return false;
    const { target } = request;
    if (mode === 'change') {
      if (await api.changeVaultPassword(target.id, current, next)) {
        toasts.show(t('vault.changed', { name }));
        return true;
      }
      current = '';
      error = t('unlock.wrong');
      return false;
    }
    if (!review) {
      const check = await api.checkProtect(target.id);
      if (needsReview(check)) {
        review = check;
        return false;
      }
    }
    const leaveOut = (review?.blockedCount ?? 0) > 0;
    if (mode === 'remove') {
      await unprotect(target, leaveOut);
      return true;
    }
    if (await protect(target, { password: next, master, hideName, hideTags, leaveOut })) return true;
    master = '';
    review = null;
    error = t('vault.wrongMaster');
    return false;
  }

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (!request || busy || !filled) return;
    error = '';
    // The same mistake twice in a row shows as a new one.
    await tick();
    if (mode !== 'remove' && next !== repeat) {
      error = t('master.mismatch');
      return;
    }
    busy = true;
    let done = false;
    try {
      done = await act();
    } catch (err) {
      error = errorText(err);
    }
    busy = false;
    if (done) return dialog?.close();
    await tick();
    if (error) (mode === 'set' ? last : first)?.focus();
  }
</script>

{#snippet field(label: string, get: () => string, set: (value: string) => void, kind: 'first' | 'last' | '' = '', fresh = false)}
  <label class="field">
    <span>{label}</span>
    <input
      {@attach (el: HTMLInputElement) => {
        if (kind === 'first') first = el;
        if (kind === 'last') last = el;
      }}
      class="input"
      type="password"
      autocomplete={fresh ? 'new-password' : 'off'}
      spellcheck="false"
      disabled={busy}
      bind:value={get, set}
    />
  </label>
{/snippet}

<dialog
  bind:this={dialog}
  class="panel-dialog"
  aria-labelledby="vault-title"
  oncancel={(e) => busy && e.preventDefault()}
  onclose={closed}
>
  {#if request}
    {const target = $derived(request.target)}
    {const say = $derived((key: string) => vaultText(target, key))}
    <form onsubmit={submit}>
      <h2 id="vault-title">{t(`vault.${mode}.title`, { name })}</h2>
      {#if review}
        <TransferReview
          check={review}
          folder={name}
          leaveOut={target.file ? t('vault.file.inUse') : t(`vault.${mode}.leaveOut`)}
          big={t('import.review.bigMove', { needed: formatSize(review.needed) })}
        />
      {:else}
        <p>{say(`${mode}.body`)}</p>
        {#if mode === 'set' && !target.sealed}<p>{say('set.public')}</p>{/if}
        {#if mode === 'change'}
          {@render field(t('vault.current'), () => current, (v) => (current = v), 'first')}
        {/if}
        {#if mode !== 'remove'}
          {@render field(say('new'), () => next, (v) => (next = v), mode === 'set' ? 'first' : '', true)}
          <StrengthMeter password={next} />
          {@render field(t('master.confirm'), () => repeat, (v) => (repeat = v), '', true)}
        {/if}
        {#if mode === 'set'}
          <Switch bind:checked={hideName} label={say('hideName')} hint={say('hideName.hint')} disabled={busy} />
          {#if target.file}
            <Switch bind:checked={hideTags} label={say('hideTags')} hint={say('hideTags.hint')} disabled={busy} />
          {/if}
          {@render field(t('master.password'), () => master, (v) => (master = v), 'last')}
          <small class="hint">{say('masterWhy')}</small>
        {/if}
      {/if}
      <ErrorText text={error} reserve />
      <div class="footer">
        <button class="btn" type="button" disabled={busy} onclick={() => dialog?.close()}>{t('common.cancel')}</button>
        <!-- A file that cannot go leaves nothing to do without it. -->
        {#if !review || (review.missing === 0 && !(target.file && review.blockedCount > 0))}
          <button class="btn primary" type="submit" disabled={busy || !filled}>
            {t(review?.blockedCount ? `vault.${mode}.without` : `vault.${mode}.submit`)}
          </button>
        {/if}
      </div>
    </form>
  {/if}
</dialog>

<style>
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 12px 0 6px;
    font-weight: 600;
  }
  .hint {
    color: var(--text-2);
  }
</style>
