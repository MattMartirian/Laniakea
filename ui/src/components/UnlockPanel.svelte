<script lang="ts">
  import { mRise } from '../lib/motion/transitions';
  import LockIcon from './LockIcon.svelte';
  import PasswordForm from './PasswordForm.svelte';
  import type { FolderNode } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { folderLabel } from '../lib/library-actions';
  import { library } from '../lib/state/library.svelte';
  import { motion } from '../lib/motion/index.svelte';

  let { folder }: { folder: FolderNode } = $props();

  const isZone = $derived(folder.zoneRoot);
  const name = $derived(isZone || folder.name ? folderLabel(folder) : t('vault.this'));

  /** The lock has opened: the panel plays its leaving animation before the folder shows. */
  let opened = $state(false);

  /** Runs after the service said yes; a wrong password never gets here, so it never waits. */
  async function settled(): Promise<void> {
    opened = true;
    await new Promise((resolve) => setTimeout(resolve, motion.duration('unlock')));
  }

  function unlock(password: string): Promise<boolean> {
    if (!isZone) return library.unlockFolder(folder.id, password, settled);
    return folder.zone === 'hidden'
      ? library.revealHidden(password, settled)
      : library.unlockPrivate(password, settled);
  }
</script>

<section class={['panel', { opened }]} aria-labelledby="unlock-title" in:mRise|global={{ kind: 'view', distance: 12 }}>
  <span class="lock"><LockIcon open={opened} size={36} /></span>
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
    display: inline-flex;
    transition: transform var(--m-unlock) ease-out;
  }
  .panel {
    transition:
      opacity var(--m-unlock) ease-in,
      transform var(--m-unlock) ease-in;
  }
  .opened {
    opacity: 0;
    pointer-events: none;
  }
  /* The lock rises a little and the panel settles; reduced motion keeps only the fade. */
  :global([data-motion='full']) .opened {
    transform: scale(0.97);
  }
  :global([data-motion='full']) .opened .lock {
    transform: scale(1.25);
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
