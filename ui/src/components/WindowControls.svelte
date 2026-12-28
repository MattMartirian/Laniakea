<script lang="ts">
  /**
   * Minimize, maximize or restore, and close, for layouts that draw their
   * own title bar. Only inside the desktop window.
   */
  import { onMount } from 'svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { hasNativeDialogs, onMaximizedChange, windowCommand } from '../lib/native';
  import { cover } from '../lib/state/cover.svelte';

  const inWindow = hasNativeDialogs();
  let maximized = $state(false);

  onMount(() => {
    const stop = onMaximizedChange((value) => (maximized = value));
    return () => void stop.then((fn) => fn());
  });
</script>

{#if inWindow}
  <div class="controls">
    <button type="button" aria-label={t('window.minimize')} onclick={() => void cover.beforeMinimize().then(() => windowCommand('minimize'))}>
      <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M0 5h10" /></svg>
    </button>
    <button
      type="button"
      aria-label={t(maximized ? 'window.restore' : 'window.maximize')}
      onclick={() => windowCommand('toggleMaximize')}
    >
      <svg viewBox="0 0 10 10" aria-hidden="true">
        {#if maximized}
          <path d="M2 0.5h7.5v7.5M0.5 2h7.5v7.5h-7.5z" />
        {:else}
          <path d="M0.5 0.5h9v9h-9z" />
        {/if}
      </svg>
    </button>
    <button type="button" class="close" aria-label={t('window.close')} onclick={() => windowCommand('close')}>
      <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M0 0l10 10M10 0L0 10" /></svg>
    </button>
  </div>
{/if}

<style>
  .controls {
    display: flex;
    align-self: stretch;
  }
  button {
    display: grid;
    place-items: center;
    width: 46px;
    border: 0;
    background: none;
    color: var(--text-2);
    transition: background-color var(--m-micro) ease-out;
  }
  button:hover {
    background: var(--surface-3);
    color: var(--text);
  }
  .close:hover {
    background: #c42b1c;
    color: #fff;
  }
  svg {
    width: 10px;
    height: 10px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1;
  }
</style>
