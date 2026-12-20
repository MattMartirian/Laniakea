<script lang="ts">
  /**
   * Immersive viewer over the whole screen. Steps through the items of the
   * current list with the arrow keys; Escape closes and focus goes back to
   * where it was. The preview keeps the item's real aspect ratio.
   */
  import { onDestroy, onMount } from 'svelte';
  import Icon from './Icon.svelte';
  import ItemDetails from './ItemDetails.svelte';
  import Preview from './Preview.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { listing } from '../lib/state/listing.svelte';
  import { mFade } from '../lib/motion/transitions';

  let { index = $bindable(), onClose }: { index: number; onClose: () => void } = $props();

  let dialog = $state<HTMLDivElement>();
  let closeButton = $state<HTMLButtonElement>();
  let showInfo = $state(true);
  let returnTo: Element | null = null;

  const source = $derived(listing.source);
  const count = $derived(source?.count ?? 0);
  const item = $derived(source?.at(index));

  // Make sure the shown item and its neighbors are loaded.
  $effect(() => {
    if (!source) return;
    for (const i of [index - 1, index, index + 1]) {
      if (i >= 0 && i < count && !source.at(i)) source.load(i);
    }
  });

  onMount(() => {
    returnTo = document.activeElement;
    closeButton?.focus();
  });

  // Give focus back unless something else already took it.
  onDestroy(() => {
    const now = document.activeElement;
    const stale = now === document.body || (dialog?.contains(now) ?? false);
    if (stale && returnTo instanceof HTMLElement) returnTo.focus();
  });

  function go(delta: number): void {
    index = Math.max(0, Math.min(count - 1, index + delta));
  }

  /** Keeps Tab inside the viewer while it is open (modal dialog). */
  function trapTab(event: KeyboardEvent): void {
    const focusable = [...(dialog?.querySelectorAll<HTMLElement>('button') ?? [])];
    if (focusable.length === 0) return;
    const first = focusable[0];
    const last = focusable[focusable.length - 1];
    if (event.shiftKey && document.activeElement === first) {
      last.focus();
      event.preventDefault();
    } else if (!event.shiftKey && document.activeElement === last) {
      first.focus();
      event.preventDefault();
    }
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape') onClose();
    else if (event.key === 'ArrowLeft') go(-1);
    else if (event.key === 'ArrowRight') go(1);
    else if (event.key === 'i') showInfo = !showInfo;
    else if (event.key === 'Tab') return trapTab(event);
    else return;
    event.preventDefault();
    event.stopPropagation();
  }
</script>

<div
  bind:this={dialog}
  class="viewer"
  role="dialog"
  aria-modal="true"
  aria-label={t('viewer.label')}
  tabindex="-1"
  onkeydown={onKeydown}
  transition:mFade={{ kind: 'view' }}
>
  <header class="bar">
    <span class="position">{t('viewer.position', { index: index + 1, count })}</span>
    <span class="title">{item?.title ?? ''}</span>
    <button
      class="btn icon ghost"
      type="button"
      aria-label={t('viewer.toggleInfo')}
      aria-pressed={showInfo}
      onclick={() => (showInfo = !showInfo)}
    >
      <Icon name="note" />
    </button>
    <button
      bind:this={closeButton}
      class="btn icon ghost"
      type="button"
      aria-label={t('viewer.close')}
      onclick={onClose}
    >
      <Icon name="close" />
    </button>
  </header>

  <div class="body">
    <div class="stage">
      <button
        class="nav prev"
        type="button"
        aria-label={t('viewer.prev')}
        disabled={index <= 0}
        onclick={() => go(-1)}
      >
        <Icon name="chevron" size={28} />
      </button>
      <div class="fit">
        {#if item}
          {#key item.id}
            <div
              class="frame"
              style:--ratio={item.width / item.height}
              in:mFade={{ kind: 'micro' }}
            >
              <Preview id={item.id} kind={item.kind} iconSize={48} />
            </div>
          {/key}
        {/if}
      </div>
      <button
        class="nav next"
        type="button"
        aria-label={t('viewer.next')}
        disabled={index >= count - 1}
        onclick={() => go(1)}
      >
        <Icon name="chevron" size={28} />
      </button>
    </div>
    {#if showInfo && item}
      <aside class="info" aria-label={t('detail.label')} transition:mFade>
        <h2>{item.title}</h2>
        <ItemDetails {item} />
      </aside>
    {/if}
  </div>
</div>

<style>
  .viewer {
    position: fixed;
    inset: 0;
    z-index: 80;
    display: flex;
    flex-direction: column;
    background: rgb(6 8 14 / 0.96);
    color: #eef0f6;
    outline: none;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
  }
  .bar :global(.btn) {
    color: inherit;
  }
  .position {
    font-size: 12px;
    color: rgb(255 255 255 / 0.6);
    font-variant-numeric: tabular-nums;
  }
  .title {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  .body {
    display: flex;
    flex: 1;
    min-height: 0;
  }
  .stage {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    flex: 1;
    min-width: 0;
    padding: 12px 64px 32px;
  }
  /* The frame fits the free space and keeps the item's aspect ratio. */
  .fit {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
    container-type: size;
  }
  .frame {
    width: min(100cqw, 100cqh * var(--ratio));
    aspect-ratio: var(--ratio);
    border-radius: var(--radius-m);
    overflow: hidden;
    box-shadow: 0 20px 60px rgb(0 0 0 / 0.5);
  }
  .nav {
    position: absolute;
    top: 50%;
    display: inline-flex;
    padding: 10px;
    border: 0;
    border-radius: 999px;
    background: rgb(255 255 255 / 0.08);
    color: inherit;
    transform: translateY(-50%);
    cursor: pointer;
  }
  .nav:hover:not(:disabled) {
    background: rgb(255 255 255 / 0.16);
  }
  .nav:disabled {
    opacity: 0.25;
    cursor: default;
  }
  .prev {
    left: 12px;
  }
  .prev :global(svg) {
    transform: rotate(180deg);
  }
  .next {
    right: 12px;
  }
  .info {
    flex: none;
    width: 300px;
    padding: 8px 20px 20px;
    overflow: auto;
    border-left: 1px solid rgb(255 255 255 / 0.08);
    background: var(--surface-1);
    color: var(--text);
  }
  .info h2 {
    margin: 4px 0 16px;
    font-size: 17px;
  }
  @media (max-width: 760px) {
    .body {
      flex-direction: column;
    }
    .stage {
      padding: 8px 8px 16px;
    }
    .nav {
      top: auto;
      bottom: 8px;
      transform: none;
    }
    .info {
      width: auto;
      max-height: 40%;
      border-left: 0;
      border-top: 1px solid rgb(255 255 255 / 0.08);
    }
  }
</style>
