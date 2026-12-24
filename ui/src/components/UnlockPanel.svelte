<script lang="ts">
  import { mRise } from '../lib/motion/transitions';
  import LockIcon from './LockIcon.svelte';
  import PasswordForm from './PasswordForm.svelte';
  import type { FolderNode } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { library } from '../lib/state/library.svelte';

  let { folder }: { folder: FolderNode } = $props();

  const isZone = $derived(folder.zoneRoot);
  const name = $derived(isZone ? t(`zone.${folder.zone}`) : folder.name);

  function unlock(password: string): Promise<boolean> {
    if (!isZone) return library.unlockFolder(folder.id, password);
    return folder.zone === 'hidden' ? library.revealHidden(password) : library.unlockPrivate(password);
  }
</script>

<section class="panel" aria-labelledby="unlock-title" in:mRise|global={{ kind: 'view', distance: 12 }}>
  <span class="lock"><LockIcon open={false} size={36} /></span>
  <h2 id="unlock-title">{t('unlock.title', { name })}</h2>
  <p>{isZone ? t('unlock.zoneBody') : t('unlock.folderBody')}</p>
  {#key folder.id}
    <PasswordForm
      id="unlock-password"
      label={t('unlock.password')}
      errorText={t('unlock.wrong')}
      autofocus
      onSubmit={unlock}
    />
  {/key}
</section>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    max-width: 420px;
    margin: auto;
    padding: 28px;
    text-align: center;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
  }
  .lock {
    color: var(--accent);
  }
  h2 {
    margin: 0;
    font-size: 18px;
  }
  p {
    margin: 0 0 8px;
    color: var(--text-2);
  }
  .panel :global(.form) {
    text-align: left;
  }
</style>
