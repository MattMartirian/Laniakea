<script lang="ts">
  import { toasts } from '../lib/state/toasts.svelte';
  import { mRise } from '../lib/motion/transitions';
  import { jobs } from '../lib/state/jobs.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import Icon from './Icon.svelte';

  // Sit above the jobs pop-up when it is open.
  const bottom = $derived(16 + (jobs.popupHeight > 0 ? jobs.popupHeight + 8 : 0));
</script>

<div class="toasts" role="status" aria-live="polite" style:bottom="{bottom}px">
  {#each toasts.list as toast (toast.id)}
    <div class="toast" transition:mRise={{ distance: 10 }}>
      <span>{toast.text}</span>
      {#if toast.action}
        {const action = $derived(toast.action)}
        <button
          class="btn ghost"
          type="button"
          onclick={() => {
            toasts.dismiss(toast.id);
            void action.run();
          }}
        >
          {action.label}
        </button>
      {/if}
      <button class="btn icon ghost close" type="button" aria-label={t('jobs.dismiss')} onclick={() => toasts.dismiss(toast.id)}>
        <Icon name="close" size={14} />
      </button>
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: 90;
    display: flex;
    flex-direction: column;
    gap: 8px;
    pointer-events: none;
  }
  .toast {
    display: flex;
    align-items: center;
    gap: 12px;
    max-width: 420px;
    pointer-events: auto;
    padding: 10px 14px;
    background: var(--surface-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.3);
  }
  .close {
    flex: none;
    width: 24px;
    height: 24px;
    margin-right: -6px;
  }
</style>
