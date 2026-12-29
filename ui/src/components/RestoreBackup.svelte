<script lang="ts">
  /**
   * Restores a backup: the file and its password first, then what it holds, and only then where it goes. Settings and
   * the first-run wizard show the same steps. With a library open it goes to that one, which it can join or replace;
   * an empty folder is the other choice, and the only one in the wizard.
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
  import ErrorText from './ErrorText.svelte';
  import PathField from './PathField.svelte';

  const ZONES: ZoneKind[] = ['public', 'private', 'hidden'];

  let path = $state('');
  let password = $state('');
  let info = $state<BackupInfo | null>(null);
  /** The folder of the library in use, if there is one. */
  let home = $state('');
  let folder = $state('');
  /** The portable program only has the library beside it, so there is no folder to choose. */
  let portable = $state(false);
  let into = $state<'merge' | 'replace'>('merge');
  let sure = $state(false);
  let current = $state('');
  /** The password of the backup is not the one of the library in use. */
  let otherPassword = $state(false);
  let busy = $state(false);
  let error = $state('');

  const locked = $derived(busy || backup.running);
  const hasLibrary = $derived(info !== null && ZONES.some((zone) => info?.parts[zone].structure));
  const atHome = $derived(hasLibrary && home !== '' && folder === home);
  const replacing = $derived(atHome && into === 'replace');
  const asksCurrent = $derived(replacing || (atHome && otherPassword));
  /** Zones whose files are not in the backup, which a replacement leaves without any. */
  const lost = $derived(ZONES.filter((zone) => !info?.parts[zone].files).map((zone) => t(`zone.${zone}`)));
  const ready = $derived(
    path !== '' && password !== '' && (!hasLibrary || folder !== '') && (!replacing || sure) && (!asksCurrent || current !== ''),
  );
  const contents = $derived.by(() => {
    if (!info) return [];
    const { parts } = info;
    const zones = ZONES.flatMap((zone) => [
      ...(parts[zone].structure ? [t('backup.structure', { zone: t(`zone.${zone}`) })] : []),
      ...(parts[zone].files ? [t('backup.files', { zone: t(`zone.${zone}`) })] : []),
    ]);
    return parts.settings ? [t('backup.settings'), ...zones] : zones;
  });

  // The wizard runs before there is a library, or with one that is not set up yet.
  api.status().then(
    (status) => {
      home = status.setUp ? (status.library ?? '') : '';
      folder ||= home;
      portable = status.portable ?? false;
    },
    () => {},
  );

  async function pickFile(): Promise<void> {
    const picked = await pickBackup(t('backup.file.pick'));
    if (!picked) return;
    path = picked;
    info = null;
    error = '';
    sure = false;
    current = '';
    otherPassword = false;
  }

  async function pickTarget(): Promise<void> {
    folder = (await pickFolder(t('backup.folder.pick'))) ?? folder;
  }

  /** Opens the file to show what it holds or, once that is on screen, restores it. */
  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (locked || !ready) return;
    busy = true;
    error = '';
    try {
      let ok: boolean;
      if (info) {
        ok = await backup.restore(
          path,
          password,
          atHome ? { into, currentPassword: asksCurrent ? current : null } : { into: 'folder', folder: hasLibrary ? folder : null },
        );
        // The backup's own password was right a moment ago, so it is the other one that is not.
        if (!ok && atHome) {
          error = t(asksCurrent ? 'unlock.wrong' : 'backup.current.needed');
          otherPassword = true;
          current = '';
          return;
        }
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

  onDestroy(() => (password = current = ''));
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
      {#if !portable}
        <PathField label={t('backup.folder')} path={folder} empty={t('backup.folder.none')} disabled={locked} onpick={() => void pickTarget()} />
      {/if}
      {#if atHome}
        <p class="note">{t('backup.home')}</p>
        <fieldset class="choices" disabled={locked}>
          <legend class="visually-hidden">{t('backup.into')}</legend>
          {#each ['merge', 'replace'] as const as option (option)}
            <label class="choice">
              <input type="radio" name="restore-into" value={option} bind:group={into} />
              <span>
                <strong>{t(`backup.into.${option}`)}</strong>
                <small>{t(`backup.into.${option}.hint`)}</small>
              </span>
            </label>
          {/each}
        </fieldset>
        {#if replacing}
          <div class="warning">
            {#if lost.length > 0}<p>{t('backup.replace.lost', { zones: lost.join(', ') })}</p>{/if}
            <label class="sure">
              <input type="checkbox" disabled={locked} bind:checked={sure} />
              <span>{t('backup.replace.sure')}</span>
            </label>
          </div>
        {/if}
        {#if asksCurrent}
          <label>
            <span>{t('backup.current')}</span>
            <input class="input" type="password" autocomplete="off" spellcheck="false" disabled={locked} bind:value={current} />
            <small>{t('backup.current.hint')}</small>
          </label>
        {/if}
      {:else if home}
        <button class="btn back" type="button" disabled={locked} onclick={() => (folder = home)}>{t('backup.home.use')}</button>
      {/if}
    {/if}
  {:else}
    <label>
      <span>{t('backup.restore.password')}</span>
      <input class="input" type="password" autocomplete="off" spellcheck="false" disabled={locked} bind:value={password} />
      <small>{t('backup.restore.password.hint')}</small>
    </label>
  {/if}
  <ErrorText text={error} />
  {#if !backup.progress?.restore}
    <button class={['btn', replacing ? 'danger' : 'primary']} type="submit" disabled={locked || !ready}>
      {busy ? t('unlock.busy') : !info ? t('backup.open') : atHome ? t(`backup.into.${into}.submit`) : t('backup.restore')}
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
  .note {
    margin: -6px 0 0;
    color: var(--text-3);
    font-size: 13px;
  }
  .choices {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .choice,
  .sure {
    flex-direction: row;
    gap: 10px;
    align-items: flex-start;
    cursor: pointer;
  }
  .choice {
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
  }
  .choice:has(input:checked) {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 8%, transparent);
  }
  .choice input,
  .sure input {
    flex: none;
    margin-top: 3px;
  }
  .choice span {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .choice small {
    color: var(--text-2);
  }
  .warning {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px 14px;
    border: 1px solid color-mix(in srgb, var(--danger) 55%, transparent);
    border-radius: var(--radius-m);
    background: color-mix(in srgb, var(--danger) 8%, transparent);
  }
  .warning p {
    margin: 0;
  }
  .btn[type='submit'],
  .back {
    align-self: flex-start;
  }
</style>
