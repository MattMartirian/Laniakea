<script lang="ts">
  /**
   * Restores a backup: the file and its password first, then what it holds, and only then where it goes. Settings and
   * the first-run wizard show the same steps.
   */
  import { onDestroy } from 'svelte';
  import { api } from '../lib/api';
  import type { BackupInfo, ZoneKind } from '../lib/api/types';
  import { formatCount, formatDate, formatSize } from '../lib/format';
  import { t } from '../lib/i18n/index.svelte';
  import { errorText } from '../lib/library-actions';
  import { pickBackup, pickFolder } from '../lib/native';
  import { backup } from '../lib/state/backup.svelte';
  import BackupProgress from './BackupProgress.svelte';
  import PathField from './PathField.svelte';

  const ZONES: ZoneKind[] = ['public', 'private', 'hidden'];

  let path = $state('');
  let password = $state('');
  let info = $state<BackupInfo | null>(null);
  let folder = $state('');
  let busy = $state(false);
  let error = $state('');

  const locked = $derived(busy || backup.running);
  const hasLibrary = $derived(info !== null && ZONES.some((zone) => info?.parts[zone].structure));
  const contents = $derived.by(() => {
    if (!info) return [];
    const { parts } = info;
    const zones = ZONES.flatMap((zone) => [
      ...(parts[zone].structure ? [t('backup.structure', { zone: t(`zone.${zone}`) })] : []),
      ...(parts[zone].files ? [t('backup.files', { zone: t(`zone.${zone}`) })] : []),
    ]);
    return parts.settings ? [t('backup.settings'), ...zones] : zones;
  });

  async function pickFile(): Promise<void> {
    const picked = await pickBackup(t('backup.file.pick'));
    if (!picked) return;
    path = picked;
    info = null;
    error = '';
  }

  async function pickTarget(): Promise<void> {
    folder = (await pickFolder(t('backup.folder.pick'))) ?? folder;
  }

  /** Opens the file to show what it holds or, once that is on screen, restores it. */
  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (locked || path === '' || password === '' || (hasLibrary && folder === '')) return;
    busy = true;
    error = '';
    try {
      let ok: boolean;
      if (info) {
        ok = await backup.restore(path, password, hasLibrary ? folder : null);
      } else {
        info = await api.inspectBackup(path, password);
        ok = info !== null;
      }
      if (!ok) {
        password = '';
        error = t('unlock.wrong');
      }
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }

  onDestroy(() => (password = ''));
</script>

<form class="restore" onsubmit={submit}>
  <PathField label={t('backup.file')} {path} empty={t('backup.file.none')} disabled={locked} onpick={() => void pickFile()} />
  {#if info}
    <div class="info">
      <strong>{t('backup.made', { date: formatDate(info.created) })}</strong>
      <span>{t('backup.contents', { size: formatSize(info.bytes), count: formatCount(info.files) })}</span>
      <ul>{#each contents as line (line)}<li>{line}</li>{/each}</ul>
    </div>
    {#if hasLibrary}
      <PathField label={t('backup.folder')} path={folder} empty={t('backup.folder.none')} disabled={locked} onpick={() => void pickTarget()} />
    {/if}
  {:else}
    <label>
      <span>{t('backup.restore.password')}</span>
      <input class="input" type="password" autocomplete="off" spellcheck="false" disabled={locked} bind:value={password} />
      <small>{t('backup.restore.password.hint')}</small>
    </label>
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if !backup.progress?.restore}
    <button class="btn primary" type="submit" disabled={locked || path === '' || password === '' || (hasLibrary && folder === '')}>
      {busy ? t('unlock.busy') : info ? t('backup.restore') : t('backup.open')}
    </button>
  {/if}
  <BackupProgress restore />
</form>

<style>
  .restore {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-weight: 600;
  }
  small {
    color: var(--text-3);
    font-weight: 400;
  }
  .info {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    background: var(--surface-2);
    font-size: 13px;
  }
  ul {
    margin: 4px 0 0;
    padding-left: 18px;
    color: var(--text-2);
  }
  .error {
    margin: 0;
    color: var(--danger);
  }
  .btn.primary {
    align-self: flex-start;
  }
</style>
