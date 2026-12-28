<script lang="ts">
  import { mRise } from '../lib/motion/transitions';
  import LockIcon from './LockIcon.svelte';
  import PasswordForm from './PasswordForm.svelte';
  import type { FolderNode, Item } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { folderLabel } from '../lib/library-actions';
  import { library } from '../lib/state/library.svelte';
  import { motion } from '../lib/motion/index.svelte';

  /** What is locked: a zone or a folder, or a file with a password of its own. `onopen` runs once a folder or a file is open. */
  let { what, onopen }: { what: { folder: FolderNode } | { file: Item }; onopen?: () => void } = $props();

  const folder = $derived('folder' in what ? what.folder : null);
  const id = $derived('folder' in what ? what.folder.id : what.file.id);
  const isZone = $derived(folder?.zoneRoot === true);
  const title = $derived.by(() => {
    if ('file' in what) return t('unlock.file.title', { name: what.file.title || t('vault.file.this') });
    return t('unlock.title', { name: isZone || what.folder.name ? folderLabel(what.folder) : t('vault.this') });
  });
  const body = $derived(t(isZone ? 'unlock.zoneBody' : folder ? 'unlock.folderBody' : 'unlock.fileBody'));

  /** The lock has opened: the panel plays its leaving animation before the folder shows. */
  let opened = $state(false);

  /** Runs after the service said yes; a wrong password never gets here, so it never waits. */
  async function settled(): Promise<void> {
    opened = true;
    await new Promise((resolve) => setTimeout(resolve, motion.duration('unlock')));
  }

  async function unlock(password: string): Promise<boolean> {
    if (!folder || !isZone) {
      const ok = await library.unlockVault(id, password, settled);
      if (ok) onopen?.();
      return ok;
    }
    return folder.zone === 'hidden'
      ? library.revealHidden(password, settled)
      : library.unlockPrivate(password, settled);
  }
</script>

<section class={['panel', { opened }]} aria-labelledby="unlock-title" in:mRise|global={{ kind: 'view', distance: 12 }}>
  <span class="lock"><LockIcon open={opened} size={36} /></span>
  <h2 id="unlock-title">{title}</h2>
  <p>{body}</p>
  {#key id}
    <PasswordForm
      id="unlock-password"
      label={t('unlock.password')}
      errorText={t('unlock.wrong')}
      autofocus={folder !== null}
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
