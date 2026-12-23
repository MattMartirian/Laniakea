<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from '../Icon.svelte';
  import { t } from '../../lib/i18n/index.svelte';

  /**
   * A small window over the wizard that explains one thing. It stays mounted and only its opacity and
   * scale move, so opening and closing can be turned around at any moment. Esc, the backdrop and the
   * buttons close it. `onClose` is the only way it changes state.
   */
  let { open, title, onClose, children }: { open: boolean; title: string; onClose: () => void; children: Snippet } = $props();

  let panel = $state<HTMLElement>();
  $effect(() => {
    if (open) panel?.focus();
  });
</script>

<svelte:window
  onkeydown={(e) => {
    if (open && e.key === 'Escape') {
      e.stopImmediatePropagation();
      onClose();
    }
  }}
/>

<div class={['help', open && 'open']} inert={!open}>
  <button class="backdrop" type="button" tabindex="-1" aria-label={t('wizard.help.close')} onclick={onClose}></button>
  <div class="panel" role="dialog" aria-modal="true" aria-label={title} tabindex="-1" bind:this={panel}>
    <header>
      <h3>{title}</h3>
      <button class="btn icon ghost" type="button" aria-label={t('wizard.help.close')} onclick={onClose}><Icon name="close" size={16} /></button>
    </header>
    <div class="content">{@render children()}</div>
    <footer><button class="btn primary" type="button" onclick={onClose}>{t('wizard.help.ok')}</button></footer>
  </div>
</div>

<style>
  .help {
    position: absolute;
    inset: 0;
    z-index: 5;
    display: grid;
    place-items: center;
    padding: 24px;
    opacity: 0;
    visibility: hidden;
    transition:
      opacity var(--m-view) ease-out,
      visibility 0s linear var(--m-view);
  }
  .help.open {
    opacity: 1;
    visibility: visible;
    transition:
      opacity var(--m-view) ease-out,
      visibility 0s;
  }
  .backdrop {
    position: absolute;
    inset: 0;
    border: 0;
    background: color-mix(in srgb, var(--bg) 70%, transparent);
    backdrop-filter: blur(3px);
    cursor: default;
  }
  .panel {
    position: relative;
    width: min(440px, 100%);
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 20px 22px;
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
    background: var(--surface-1);
    box-shadow: 0 24px 64px rgb(0 0 0 / 0.45);
    outline: none;
    transform: translateY(8px) scale(0.97);
    transition: transform var(--m-view) cubic-bezier(0.3, 0.8, 0.3, 1);
  }
  .open .panel {
    transform: none;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  h3 {
    margin: 0;
    font-size: 17px;
  }
  .content {
    color: var(--text-2);
    line-height: 1.55;
  }
  .content :global(p) {
    margin: 0 0 10px;
  }
  .content :global(p:last-child) {
    margin: 0;
  }
  footer {
    display: flex;
    justify-content: flex-end;
  }
</style>
