<script lang="ts">
  /** Folder as a secondary filter: the path in a button, the tree in a popover. */
  import Icon from '../../components/Icon.svelte';
  import Sidebar from '../../components/Sidebar.svelte';
  import type { FolderNode } from '../../lib/api/types';
  import { t } from '../../lib/i18n/index.svelte';
  import { library } from '../../lib/state/library.svelte';
  import { mRise } from '../../lib/motion/transitions';

  let {
    onRevealHidden,
    onUnlockAll,
  }: { onRevealHidden: () => void; onUnlockAll: () => void } = $props();

  let open = $state(false);
  let button = $state<HTMLButtonElement>();

  function label(node: FolderNode): string {
    return node.zoneRoot ? t(`zone.${node.zone}`) : node.name;
  }

  const path = $derived(
    library.path.length === 0 ? t('zone.root') : library.path.map(label).join(' / '),
  );

  // Move focus into the tree, on the folder that is open now.
  $effect(() => {
    if (open) queueMicrotask(() => document.getElementById(`tree-${library.currentId}`)?.focus());
  });

  function close(): void {
    open = false;
    button?.focus();
  }
</script>

<div class="scope">
  <span class="label">{t('tags.scope')}</span>
  <button
    bind:this={button}
    type="button"
    class="current"
    aria-haspopup="dialog"
    aria-expanded={open}
    title={t('tags.scopeChange')}
    onclick={() => (open = !open)}
  >
    <Icon name={library.current?.locked ? 'lock' : 'folder'} size={16} />
    <span class="path">{path}</span>
    <Icon name="chevron" size={14} />
  </button>
  {#if open}
    <div class="backdrop" role="presentation" onclick={() => (open = false)}></div>
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions (Escape closes the popover) -->
    <div
      class="popover"
      role="dialog"
      aria-label={t('tags.scopeChange')}
      tabindex="-1"
      onkeydown={(e) => e.key === 'Escape' && close()}
      transition:mRise
    >
      <Sidebar compact showLogo={false} showFooter={false} {onRevealHidden} {onUnlockAll} onNavigate={close} />
    </div>
  {/if}
</div>

<style>
  .scope {
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .label {
    font-size: 13px;
    color: var(--text-3);
    white-space: nowrap;
  }
  .current {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    height: 34px;
    padding: 0 10px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--surface-1);
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  .current:hover {
    border-color: var(--accent);
  }
  .current :global(svg:last-child) {
    transform: rotate(90deg);
    color: var(--text-3);
  }
  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 50;
  }
  .popover {
    position: absolute;
    top: 42px;
    left: 0;
    z-index: 51;
    width: 300px;
    height: min(460px, 70vh);
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    overflow: hidden;
    box-shadow: 0 16px 40px rgb(0 0 0 / 0.4);
  }
  .popover :global(.sidebar) {
    border-right: 0;
  }
</style>
