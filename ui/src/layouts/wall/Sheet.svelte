<script lang="ts">
  /**
   * Bottom sheet, the phone pattern: slides up over the wall, Escape or the
   * backdrop closes it, and focus returns to the dock button that opened it.
   */
  import { onDestroy, onMount, type Snippet } from 'svelte';
  import Icon from '../../components/Icon.svelte';
  import { t } from '../../lib/i18n/index.svelte';
  import { mRise } from '../../lib/motion/transitions';

  let { title, onClose, children }: { title: string; onClose: () => void; children: Snippet } =
    $props();

  let sheet = $state<HTMLDivElement>();
  let returnTo: Element | null = null;

  onMount(() => {
    returnTo = document.activeElement;
    sheet?.querySelector<HTMLElement>('input, [tabindex="0"], button:not(.close)')?.focus();
  });

  onDestroy(() => {
    const now = document.activeElement;
    const stale = now === document.body || (sheet?.contains(now) ?? false);
    if (stale && returnTo instanceof HTMLElement) returnTo.focus();
  });
</script>

<div class="backdrop" role="presentation" onclick={onClose}></div>
<div
  bind:this={sheet}
  class="sheet"
  role="dialog"
  aria-modal="true"
  aria-label={title}
  tabindex="-1"
  onkeydown={(e) => {
    if (e.key === 'Escape') {
      e.stopPropagation();
      onClose();
    }
  }}
  transition:mRise={{ kind: 'view', distance: 40 }}
>
  <header>
    <span class="grip" aria-hidden="true"></span>
    <h2>{title}</h2>
    <button class="btn icon ghost close" type="button" aria-label={t('wall.close')} onclick={onClose}>
      <Icon name="close" />
    </button>
  </header>
  <div class="body">{@render children()}</div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 60;
    background: rgb(0 0 0 / 0.4);
  }
  .sheet {
    position: fixed;
    inset: auto 0 0 0;
    z-index: 61;
    display: flex;
    flex-direction: column;
    width: min(560px, 100vw);
    max-height: 75vh;
    margin-inline: auto;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-bottom: 0;
    border-radius: 18px 18px 0 0;
    box-shadow: 0 -16px 48px rgb(0 0 0 / 0.4);
    outline: none;
  }
  header {
    position: relative;
    display: flex;
    align-items: center;
    padding: 14px 12px 6px 20px;
  }
  .grip {
    position: absolute;
    top: 6px;
    left: 50%;
    width: 36px;
    height: 4px;
    border-radius: 2px;
    background: var(--border);
    transform: translateX(-50%);
  }
  h2 {
    flex: 1;
    margin: 0;
    font-size: 16px;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
    padding: 8px 16px 20px;
    overflow: auto;
  }
</style>
