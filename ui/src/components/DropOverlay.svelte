<script lang="ts">
  /**
   * Files dragged onto the window: shows where they will go, and on drop
   * starts copying them in the background. The UI stays usable meanwhile.
   */
  import { onDestroy, onMount } from 'svelte';
  import Icon from './Icon.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { canAdd, currentTarget, folderLabel, importDropped } from '../lib/library-actions';
  import { mFade } from '../lib/motion/transitions';
  import { onFileDrop } from '../lib/native';
  import { cover } from '../lib/state/cover.svelte';

  let dragging = $state(false);
  let stop: (() => void) | null = null;
  let destroyed = false;

  const target = $derived(currentTarget());
  const allowed = $derived(canAdd(target));

  /** Dialogs own the screen while open: drops then do nothing. */
  function dialogOpen(): boolean {
    return document.querySelector('dialog[open]') !== null;
  }

  onMount(() => {
    void onFileDrop({
      hover: (on) => {
        cover.receiving = on;
        dragging = on && !dialogOpen();
      },
      drop: (paths) => {
        if (!dialogOpen()) importDropped(paths);
      },
    }).then((unlisten) => {
      if (destroyed) unlisten();
      else stop = unlisten;
    });
  });

  onDestroy(() => {
    destroyed = true;
    stop?.();
    cover.receiving = false;
  });
</script>

{#if dragging}
  <div class={["drop", { blocked: !allowed }]} transition:mFade aria-hidden="true">
    <div class="card">
      <Icon name={allowed ? 'upload' : 'lock'} size={28} />
      <p>
        {allowed && target ? t('drop.into', { folder: folderLabel(target) }) : t('folder.publicOnly')}
      </p>
    </div>
  </div>
{/if}

<style>
  .drop {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: grid;
    place-items: center;
    padding: 24px;
    pointer-events: none;
    background: color-mix(in srgb, var(--bg) 55%, transparent);
  }
  .drop::before {
    content: '';
    position: absolute;
    inset: 12px;
    border: 2px dashed var(--accent);
    border-radius: var(--radius-l);
  }
  .blocked::before {
    border-color: var(--text-3);
  }
  .card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 20px 28px;
    color: var(--accent);
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.35);
  }
  .blocked .card {
    color: var(--text-2);
  }
  .card p {
    margin: 0;
    color: var(--text);
    font-weight: 600;
  }
</style>
