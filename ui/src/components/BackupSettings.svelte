<script lang="ts">
  /** Makes a backup of everything, or of the parts picked, and restores one. Needs the desktop window to pick files. */
  import { onDestroy } from 'svelte';
  import type { BackupParts, ZoneKind } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { errorText } from '../lib/library-actions';
  import { pickBackupTarget } from '../lib/native';
  import { backup } from '../lib/state/backup.svelte';
  import BackupProgress from './BackupProgress.svelte';
  import PathField from './PathField.svelte';
  import RestoreBackup from './RestoreBackup.svelte';
  import Reveal from './Reveal.svelte';
  import Switch from './Switch.svelte';

  // Hidden is always listed, and reads the same whether or not there is anything in it.
  const ZONES: ZoneKind[] = ['public', 'private', 'hidden'];
  const whole = (): BackupParts => ({
    settings: true,
    public: { structure: true, files: true },
    private: { structure: true, files: true },
    hidden: { structure: true, files: true },
  });

  let all = $state(true);
  let parts = $state(whole());
  let path = $state('');
  let password = $state('');
  let busy = $state(false);
  let error = $state('');

  const locked = $derived(busy || backup.running);
  const nothing = $derived(!all && !parts.settings && !ZONES.some((zone) => parts[zone].structure));

  function setStructure(zone: ZoneKind, on: boolean): void {
    parts[zone] = { structure: on, files: on && parts[zone].files };
  }

  function setFiles(zone: ZoneKind, on: boolean): void {
    parts[zone] = { structure: on || parts[zone].structure, files: on };
  }

  async function pick(): Promise<void> {
    const now = new Date();
    const day = [now.getFullYear(), now.getMonth() + 1, now.getDate()].map((n) => String(n).padStart(2, '0')).join('-');
    path = (await pickBackupTarget(t('backup.target.pick'), `Laniakea ${day}.lkbackup`)) ?? path;
  }

  async function create(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (locked || nothing || path === '' || password === '') return;
    busy = true;
    error = '';
    const attempt = password;
    password = '';
    try {
      if (!(await backup.create(path, attempt, all ? whole() : $state.snapshot(parts)))) error = t('unlock.wrong');
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }

  onDestroy(() => (password = ''));
</script>

<section aria-labelledby="backup-create-title">
  <h3 id="backup-create-title">{t('backup.create.title')}</h3>
  <p class="hint">{t('backup.create.body')}</p>
  <form onsubmit={create}>
    <div class="list">
      <Switch flat label={t('backup.all')} hint={t('backup.all.hint')} disabled={locked} bind:checked={all} />
    </div>
    <Reveal open={!all}>
      <div class="list">
        <Switch flat label={t('backup.settings')} hint={t('backup.settings.hint')} disabled={locked} bind:checked={parts.settings} />
        {#each ZONES as zone (zone)}
          <Switch
            flat
            label={t('backup.structure', { zone: t(`zone.${zone}`) })}
            hint={t('backup.structure.hint')}
            disabled={locked}
            bind:checked={() => parts[zone].structure, (on) => setStructure(zone, on)}
          />
          <Switch
            flat
            label={t('backup.files', { zone: t(`zone.${zone}`) })}
            hint={t('backup.files.hint')}
            disabled={locked}
            bind:checked={() => parts[zone].files, (on) => setFiles(zone, on)}
          />
        {/each}
      </div>
    </Reveal>
    <PathField label={t('backup.target')} {path} empty={t('backup.target.none')} disabled={locked} onpick={() => void pick()} />
    <label>
      <span>{t('backup.password')}</span>
      <input class="input" type="password" autocomplete="off" spellcheck="false" disabled={locked} bind:value={password} />
    </label>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if !backup.progress || backup.progress.restore}
      <button class="btn primary" type="submit" disabled={locked || nothing || path === '' || password === ''}>
        {busy ? t('unlock.busy') : t('backup.create')}
      </button>
    {/if}
    <BackupProgress restore={false} />
  </form>
</section>

<section aria-labelledby="backup-restore-title">
  <h3 id="backup-restore-title">{t('backup.restore.title')}</h3>
  <p class="hint">{t('backup.restore.body')}</p>
  <RestoreBackup />
</section>

<style>
  section + section {
    margin-top: 32px;
  }
  h3 {
    margin: 0 0 6px;
    font-size: 17px;
    font-weight: 600;
  }
  .hint {
    margin: 0 0 14px;
    color: var(--text-3);
    font-size: 12.5px;
    line-height: 1.45;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .list {
    padding: 0 14px;
    border: 1px solid color-mix(in srgb, var(--border) 80%, transparent);
    border-radius: var(--radius-m);
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-weight: 600;
  }
  .error {
    margin: 0;
    color: var(--danger);
  }
  .btn.primary {
    align-self: flex-start;
  }
</style>
