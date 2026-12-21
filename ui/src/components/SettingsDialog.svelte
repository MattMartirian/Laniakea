<script lang="ts">
  import { i18n, LOCALES, t, type Locale } from '../lib/i18n/index.svelte';
  import { motion, type MotionPreference } from '../lib/motion/index.svelte';
  import { settings, type Theme } from '../lib/state/settings.svelte';
  import { library } from '../lib/state/library.svelte';
  import { isLive } from '../lib/api';
  import LibrarySettings from './LibrarySettings.svelte';
  import MasterSettings from './MasterSettings.svelte';
  import MenuSettings from './MenuSettings.svelte';

  let { onUnlockAll }: { onUnlockAll: () => void } = $props();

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

  <fieldset class="field">
    <legend>{t('settings.behavior')}</legend>
    <label class="radio">
      <input
        type="checkbox"
        checked={settings.askBeforeDelete}
        onchange={(e) => settings.setAskBeforeDelete(e.currentTarget.checked)}
      />
      {t('settings.askBeforeDelete')}
    </label>
    <label class="radio">
      <input
        type="checkbox"
        checked={settings.showJobsPopup}
        onchange={(e) => settings.setShowJobsPopup(e.currentTarget.checked)}
      />
      {t('settings.showJobsPopup')}
    </label>
    <small class="hint">{t('settings.showJobsPopup.hint')}</small>
    <label class="radio">
      <input
        type="checkbox"
        checked={settings.showHiddenZone}
        onchange={(e) => {
          settings.setShowHiddenZone(e.currentTarget.checked);
          void library.refresh();
        }}
      />
      {t('settings.showHiddenZone')}
    </label>
    <small class="hint">{t('settings.showHiddenZone.hint')}</small>
  </fieldset>

  {#if isLive}
    <hr />
    <LibrarySettings />
  {/if}
  <hr />
  <fieldset class="field">
    <legend>{t('settings.zones')}</legend>
    <button
      class="btn"
      type="button"
      onclick={() => {
        dialog?.close();
        onUnlockAll();
      }}
    >
      {t('master.unlockAll')}
    </button>
  </fieldset>
  <hr />
  <MasterSettings />
  <hr />
  <MenuSettings />

  <div class="footer">
    <button class="btn primary" type="button" onclick={() => dialog?.close()}>
      {t('common.done')}
    </button>
  </div>
</dialog>

<style>
  .dialog {
    width: min(480px, calc(100vw - 32px));
    max-height: min(88vh, 900px);
    overflow-y: auto;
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
  .hint {
    margin-left: 26px;
    color: var(--text-3);
  }
  hr {
    margin: 4px 0 16px;
    border: 0;
    border-top: 1px solid var(--border);
  }
  .footer {
    position: sticky;
    bottom: -24px;
    padding: 12px 0 0;
    background: var(--surface-1);
    display: flex;
    justify-content: flex-end;
  }
</style>
