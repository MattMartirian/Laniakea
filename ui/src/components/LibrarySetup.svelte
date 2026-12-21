<script lang="ts">
  /**
   * First run: the user decides where the library lives (GDD 5.5). The
   * suggested folder is the per-user one; any other folder works too.
   */
  import Logo from './Logo.svelte';
  import { api } from '../lib/api';
  import { t } from '../lib/i18n/index.svelte';
  import { errorText } from '../lib/library-actions';
  import { hasNativeDialogs, pickFolder } from '../lib/native';
  import { mFade } from '../lib/motion/transitions';

  let { suggested, onReady }: { suggested: string; onReady: (path: string) => void } = $props();

  let chosen = $state('');
  let busy = $state(false);
  let error = $state('');

  const path = $derived(chosen || suggested);

  async function choose(): Promise<void> {
    const picked = await pickFolder(t('setup.dialogTitle'), path);
    if (picked) {
      chosen = picked;
      error = '';
    }
  }

  async function confirm(): Promise<void> {
    busy = true;
    error = '';
    try {
      onReady(await api.chooseLibrary(path));
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<main class="setup" transition:mFade={{ kind: 'view' }}>
  <section class="panel" aria-labelledby="setup-title">
    <Logo size={44} />
    <h1 id="setup-title">{t('setup.title')}</h1>
    <p>{t('setup.body')}</p>

    <span class="label" id="setup-location">{t('setup.location')}</span>
    <div class="location" aria-labelledby="setup-location">
      <code title={path}>{path}</code>
      {#if hasNativeDialogs()}
        <button class="btn" type="button" disabled={busy} onclick={choose}>{t('setup.choose')}</button>
      {/if}
    </div>
    <p class="note">{t('setup.note')}</p>

    <p class="error" role="alert">{error}</p>
    <button class="btn primary go" type="button" disabled={busy} onclick={confirm}>
      {busy ? t('setup.busy') : t('setup.continue')}
    </button>
  </section>
</main>

<style>
  .setup {
    display: grid;
    place-items: center;
    min-height: 100vh;
    padding: 24px;
    background:
      radial-gradient(circle at 30% 20%, color-mix(in srgb, var(--accent) 14%, transparent), transparent 55%),
      var(--bg);
  }
  .panel {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    width: min(560px, 100%);
    padding: 32px;
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
    background: var(--surface-1);
    box-shadow: 0 24px 64px rgb(0 0 0 / 0.35);
  }
  h1 {
    margin: 16px 0 8px;
    font-size: 22px;
  }
  p {
    margin: 0 0 20px;
    color: var(--text-2);
  }
  .label {
    margin-bottom: 6px;
    font-weight: 600;
  }
  .location {
    display: flex;
    gap: 8px;
    align-items: center;
    width: 100%;
  }
  code {
    flex: 1;
    min-width: 0;
    padding: 9px 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    border: 1px solid var(--border);
    border-radius: var(--radius-s);
    background: var(--surface-2);
    font-size: 13px;
  }
  .note {
    margin: 10px 0 0;
    font-size: 13px;
  }
  .error {
    min-height: 1.4em;
    margin: 12px 0;
    color: var(--danger);
  }
  .go {
    align-self: flex-end;
  }
</style>
