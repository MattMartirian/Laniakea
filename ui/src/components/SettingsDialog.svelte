<script lang="ts">
  import { i18n, LOCALES, t, type Locale } from '../lib/i18n/index.svelte';
  import { motion, type MotionPreference } from '../lib/motion/index.svelte';
  import { ORPHAN_POLICIES, settings, type Theme } from '../lib/state/settings.svelte';
  import { library } from '../lib/state/library.svelte';
  import { isLive } from '../lib/api';
  import LibrarySettings from './LibrarySettings.svelte';
  import MasterSettings from './MasterSettings.svelte';
  import MenuSettings from './MenuSettings.svelte';

  let { onUnlockAll }: { onUnlockAll: () => void } = $props();

  let dialog = $state<HTMLDialogElement>();

  type Category = 'general' | 'behavior' | 'library' | 'security' | 'menus';
  const CATEGORIES = $derived<Category[]>(
    isLive ? ['general', 'behavior', 'library', 'security', 'menus'] : ['general', 'behavior', 'security', 'menus'],
  );
  let category = $state<Category>('general');

  /** Arrow keys move through the categories, like tabs. */
  function onTabKey(event: KeyboardEvent): void {
    const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
    if (!step && event.key !== 'Home' && event.key !== 'End') return;
    event.preventDefault();
    const at = CATEGORIES.indexOf(category);
    const next =
      event.key === 'Home' ? 0 : event.key === 'End' ? CATEGORIES.length - 1 : (at + step + CATEGORIES.length) % CATEGORIES.length;
    category = CATEGORIES[next];
    document.getElementById(`settings-tab-${category}`)?.focus();
  }

  export function open(): void {
    dialog?.showModal();
  }

  const MOTION: MotionPreference[] = ['system', 'full', 'reduced', 'none'];
  const THEMES: Theme[] = ['dark', 'light'];
</script>

<dialog bind:this={dialog} class="dialog" aria-labelledby="settings-title">
  <div class="shell">
    <nav class="cats" aria-label={t('settings.title')}>
      <h2 id="settings-title">{t('settings.title')}</h2>
      <div role="tablist" aria-orientation="vertical" tabindex="-1" onkeydown={onTabKey}>
        {#each CATEGORIES as id (id)}
          <button
            id={`settings-tab-${id}`}
            class={['cat', { on: category === id }]}
            type="button"
            role="tab"
            aria-selected={category === id}
            aria-controls="settings-panel"
            tabindex={category === id ? 0 : -1}
            onclick={() => (category = id)}
          >
            {t(`settings.cat.${id}`)}
          </button>
        {/each}
      </div>
    </nav>

    <div class="main">
      <div
        id="settings-panel"
        class={['pane', { single: category === 'library' || category === 'menus' }]}
        role="tabpanel"
        aria-labelledby={`settings-tab-${category}`}
      >
        <h3 class="pane-title">{t(`settings.cat.${category}`)}</h3>

        {#if category === 'general'}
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
        {:else if category === 'behavior'}
          <fieldset class="field">
            <label class="radio">
              <input
                type="checkbox"
                checked={settings.openOnClick}
                onchange={(e) => settings.setOpenOnClick(e.currentTarget.checked)}
              />
              {t('settings.openOnClick')}
            </label>
            <small class="hint">{t('settings.openOnClick.hint')}</small>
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
          <fieldset class="field">
            <legend>{t('settings.orphanTags')}</legend>
            {#each ORPHAN_POLICIES as option (option)}
              <label class="radio">
                <input
                  type="radio"
                  name="orphan-tags"
                  value={option}
                  checked={settings.orphanPolicy === option}
                  onchange={() => settings.setOrphanPolicy(option)}
                />
                {t(`settings.orphanTags.${option}`)}
              </label>
            {/each}
            <label class="radio">
              <input
                type="checkbox"
                checked={settings.suggestTagTypos}
                onchange={(e) => settings.setSuggestTagTypos(e.currentTarget.checked)}
              />
              {t('settings.suggestTagTypos')}
            </label>
            <small class="hint">{t('settings.suggestTagTypos.hint')}</small>
          </fieldset>
        {:else if category === 'library'}
          <LibrarySettings />
        {:else if category === 'security'}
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
        {:else}
          <MenuSettings />
        {/if}
      </div>

      <div class="footer">
        <button class="btn primary" type="button" onclick={() => dialog?.close()}>
          {t('common.done')}
        </button>
      </div>
    </div>
  </div>
</dialog>

<style>
  .dialog {
    width: min(820px, calc(100vw - 32px));
    height: min(80vh, 640px);
    padding: 0;
    overflow: hidden;
    color: var(--text);
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
  }
  .dialog::backdrop {
    background: rgb(0 0 0 / 0.55);
  }
  .shell {
    display: grid;
    grid-template-columns: 200px 1fr;
    height: 100%;
  }
  .cats {
    padding: 20px 10px;
    overflow-y: auto;
    background: var(--surface-2);
    border-right: 1px solid var(--border);
  }
  h2 {
    margin: 0 0 14px 10px;
    font-size: 18px;
  }
  [role='tablist'] {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .cat {
    padding: 7px 10px;
    text-align: left;
    color: var(--text-2);
    background: none;
    border: 0;
    border-radius: var(--radius-s);
    cursor: pointer;
  }
  .cat:hover {
    background: var(--surface-3);
  }
  .cat.on {
    color: var(--text);
    font-weight: 600;
    background: var(--surface-3);
  }
  .main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .pane {
    flex: 1;
    min-height: 0;
    padding: 20px 28px 8px;
    overflow-y: auto;
  }
  .pane-title {
    margin: 0 0 18px;
    font-size: 20px;
  }
  /* Categories made of one block already carry their own heading. */
  .single :global(h3:not(.pane-title)) {
    display: none;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0 0 20px;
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
    display: flex;
    justify-content: flex-end;
    padding: 12px 28px;
    border-top: 1px solid var(--border);
  }
</style>
