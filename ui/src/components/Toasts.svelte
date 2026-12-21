<script lang="ts">
  import { toasts } from '../lib/state/toasts.svelte';
  import { mRise } from '../lib/motion/transitions';
  import { jobs } from '../lib/state/jobs.svelte';

  // Sit above the jobs pop-up when it is open.
  const bottom = $derived(16 + (jobs.popupHeight > 0 ? jobs.popupHeight + 8 : 0));
</script>

<div class="toasts" role="status" aria-live="polite" style:bottom="{bottom}px">
  {#each toasts.list as toast (toast.id)}
    <div class="toast" transition:mRise={{ distance: 10 }}>{toast.text}</div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: 50;
    display: flex;
    flex-direction: column;
    gap: 8px;
    pointer-events: none;
  }
  .toast {
    max-width: 360px;
    padding: 10px 14px;
    background: var(--surface-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.3);
  }
</style>
