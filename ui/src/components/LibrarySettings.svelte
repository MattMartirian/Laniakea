<script lang="ts">
  /**
   * Where the library lives, and switching to another folder. Switching opens
   * (or creates) a library there; the current one stays as it is on disk.
   */
  import ErrorText from './ErrorText.svelte';
  import { api, isLive } from '../lib/api';
  import { t } from '../lib/i18n/index.svelte';
  import { errorText } from '../lib/library-actions';
  import { hasNativeDialogs, pickFolder } from '../lib/native';
  import { library } from '../lib/state/library.svelte';

  let path = $state('');
  let portable = $state(false);
  let busy = $state(false);
  let error = $state('');

  // Shown only when talking to the service (SettingsDialog checks isLive).
  // Read again whenever the library reloads, e.g. right after first run.
  $effect(() => {
    void library.version;
    if (isLive) api.status().then((s) => ((path = s.library ?? ''), (portable = s.portable ?? false)), () => {});
  });

  async function change(): Promise<void> {
    const picked = await pickFolder(t('settings.library.pickTitle'), path || undefined);
    if (!picked) return;
    busy = true;
    error = '';
    try {
      path = await api.chooseLibrary(picked);
      await library.switched();
      await api.scan();
      await library.refresh();
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<section class="library" aria-labelledby="library-settings-title">
  <h3 id="library-settings-title">{t('settings.library')}</h3>
  <code title={path}>{path}</code>
  <p class="hint">{t(portable ? 'settings.library.portable' : 'settings.library.hint')}</p>
  {#if hasNativeDialogs() && !portable}
    <button class="btn" type="button" disabled={busy} onclick={change}>
      {busy ? t('setup.busy') : t('settings.library.change')}
    </button>
  {/if}
  <ErrorText text={error} reserve />
</section>

<style>
  h3 {
    margin: 0 0 8px;
    font-size: 15px;
  }
  code {
    display: block;
    padding: 8px 10px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    border: 1px solid var(--border);
    border-radius: var(--radius-s);
    background: var(--surface-2);
    font-size: 13px;
  }
  .hint {
    margin: 8px 0;
    color: var(--text-2);
    font-size: 13px;
  }
</style>
