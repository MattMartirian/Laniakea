<script lang="ts">
  import { i18n, LOCALES, t, type Locale } from '../lib/i18n/index.svelte';
  import { motion, type MotionPreference } from '../lib/motion/index.svelte';
  import { settings, type Theme } from '../lib/state/settings.svelte';

  let dialog = $state<HTMLDialogElement>();

  export function open(): void {
    dialog?.showModal();
  }

  const MOTION: MotionPreference[] = ['system', 'full', 'reduced', 'none'];
  const THEMES: Theme[] = ['dark', 'light'];
</script>

<dialog bind:this={dialog} class="dialog" aria-labelledby="settings-title">
  <h2 id="settings-title">{t('settings.title')}</h2>

  <label class="field">
    <span>{t('settings.language')}</span>
    <select
      class="input"
      value={i18n.locale}
      onchange={(e) => i18n.set(e.currentTarget.value as Locale)}
    >
      {#each LOCALES as locale (locale.id)}
        <option value={locale.id}>{locale.label}</option>
      {/each}
    </select>
  </label>

  <fieldset class="field">
    <legend>{t('settings.motion')}</legend>
    {#each MOTION as option (option)}
      <label class="radio">
        <input
          type="radio"
          name="motion"
          value={option}
          checked={motion.preference === option}
          onchange={() => motion.set(option)}
        />
        {t(`settings.motion.${option}`)}
      </label>
    {/each}
  </fieldset>

  <fieldset class="field">
    <legend>{t('settings.theme')}</legend>
    {#each THEMES as option (option)}
      <label class="radio">
        <input
          type="radio"
          name="theme"
          value={option}
          checked={settings.theme === option}
          onchange={() => settings.setTheme(option)}
        />
        {t(`settings.theme.${option}`)}
      </label>
    {/each}
  </fieldset>

  <div class="footer">
    <button class="btn primary" type="button" onclick={() => dialog?.close()}>
      {t('common.done')}
    </button>
  </div>
</dialog>

<style>
  .dialog {
    width: min(420px, calc(100vw - 32px));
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
    margin: 0 0 16px;
    font-size: 18px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0 0 16px;
    padding: 0;
    border: 0;
  }
  legend,
  .field > span {
    margin-bottom: 4px;
    font-weight: 600;
  }
  .radio {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .footer {
    display: flex;
    justify-content: flex-end;
  }
</style>
