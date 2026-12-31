<script lang="ts">
  import { toasts } from '../lib/state/toasts.svelte';
  import { mRise } from '../lib/motion/transitions';
  import { jobs } from '../lib/state/jobs.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import Icon from './Icon.svelte';

  // Sit above the jobs pop-up when it is open.
  const bottom = $derived(16 + (jobs.popupHeight > 0 ? jobs.popupHeight + 8 : 0));

  let region = $state<HTMLElement>();

  // The notices live in one element that is never moved. It is a popover, so it sits in the top layer, and every
  // time a modal dialog opens it is shown again so it stays above that dialog's backdrop. That happens in the same
  // task as the opening, before anything is painted, and the notices inside are not touched.
  // A modal dialog makes everything outside it inert, notices included, so clicks never reach them. The handlers
  // below pass a click that lands on a notice's button on to that button, and show its hover.
  $effect(() => {
    const el = region;
    if (!el) return;
    const raise = () => {
      el.hidePopover();
      el.showPopover();
    };
    el.showPopover();
    const dialogs = new MutationObserver(raise);
    dialogs.observe(document.body, { subtree: true, attributes: true, attributeFilter: ['open'] });

    const buttonAt = (x: number, y: number): HTMLButtonElement | null => {
      for (const b of el.querySelectorAll<HTMLButtonElement>('.toast button')) {
        const r = b.getBoundingClientRect();
        if (x >= r.left && x <= r.right && y >= r.top && y <= r.bottom) return b;
      }
      return null;
    };
    const overToast = (x: number, y: number): boolean =>
      [...el.querySelectorAll('.toast')].some((n) => {
        const r = n.getBoundingClientRect();
        return x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
      });
    const swallow = (e: Event): void => {
      const m = e as MouseEvent;
      if (!document.querySelector('dialog:modal') || !overToast(m.clientX, m.clientY)) return;
      e.stopPropagation();
      e.preventDefault();
      if (e.type === 'click') buttonAt(m.clientX, m.clientY)?.click();
    };
    let hot: HTMLButtonElement | null = null;
    const hover = (e: MouseEvent): void => {
      const over = document.querySelector('dialog:modal') ? buttonAt(e.clientX, e.clientY) : null;
      if (over === hot) return;
      hot?.classList.remove('hot');
      over?.classList.add('hot');
      document.documentElement.style.cursor = over ? 'pointer' : '';
      hot = over;
    };
    const kinds = ['pointerdown', 'pointerup', 'mousedown', 'mouseup', 'click'];
    for (const k of kinds) window.addEventListener(k, swallow, true);
    window.addEventListener('mousemove', hover, true);
    return () => {
      dialogs.disconnect();
      for (const k of kinds) window.removeEventListener(k, swallow, true);
      window.removeEventListener('mousemove', hover, true);
      document.documentElement.style.cursor = '';
      if (el.matches(':popover-open')) el.hidePopover();
    };
  });
</script>

<div class="toasts" role="status" aria-live="polite" style:bottom="{bottom}px" bind:this={region} popover="manual">
  {#each toasts.list as toast (toast.id)}
    <div class="toast" transition:mRise={{ distance: 10 }}>
      <span class="text">{toast.text}</span>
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
    inset: auto 16px 16px auto;
    margin: 0;
    padding: 0;
    border: 0;
    background: none;
    overflow: visible;
    color: inherit;
    width: max-content;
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
  .text {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .toast :global(button.hot) {
    background: var(--surface-2);
  }
  .close {
    flex: none;
    width: 24px;
    height: 24px;
    margin-right: -6px;
  }
</style>
