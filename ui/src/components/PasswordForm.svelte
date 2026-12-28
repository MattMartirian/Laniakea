<script lang="ts">
  /**
   * Shared password prompt for zones, folders and the hidden zone, so every
   * unlock looks and behaves the same (V-07). The field is cleared after each
   * attempt so the password does not linger in the DOM.
   */
  import { tick } from 'svelte';
  import ErrorText from './ErrorText.svelte';
  import { t } from '../lib/i18n/index.svelte';

  let {
    id,
    label,
    errorText,
    autofocus = false,
    onSubmit,
  }: {
    id: string;
    label: string;
    errorText: string;
    autofocus?: boolean;
    onSubmit: (password: string) => Promise<boolean>;
  } = $props();

  let password = $state('');
  let busy = $state(false);
  let failed = $state(false);
  let input = $state<HTMLInputElement>();

  $effect(() => {
    if (autofocus) input?.focus();
  });

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy || password === '') return;
    busy = true;
    failed = false;
    const attempt = password;
    password = '';
    const ok = await onSubmit(attempt);
    busy = false;
    if (!ok) {
      failed = true;
      // It takes the focus again only once it is no longer disabled.
      await tick();
      input?.focus();
    }
  }
</script>

<form class="form" onsubmit={submit}>
  <label for={id}>{label}</label>
  <div class="line">
    <input
      bind:this={input}
      {id}
      class="input"
      type="password"
      autocomplete="off"
      spellcheck="false"
      disabled={busy}
      aria-invalid={failed}
      aria-describedby={failed ? `${id}-error` : undefined}
      bind:value={password}
    />
    <button class="btn primary" type="submit" disabled={busy || password === ''}>
      {busy ? t('unlock.busy') : t('unlock.submit')}
    </button>
  </div>
  <ErrorText id={`${id}-error`} text={failed ? errorText : ''} reserve />
</form>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: 100%;
  }
  label {
    font-weight: 600;
  }
  .line {
    display: flex;
    gap: 8px;
  }
</style>
