<script lang="ts">
  /** Per-row actions menu (WAI-ARIA menu button pattern). */
  import Icon, { type IconName } from './Icon.svelte';
  import type { ZoneKind } from '../lib/api/types';
  import { actionLabel, type ItemAction } from '../lib/actions';
  import { t } from '../lib/i18n/index.svelte';
  import { mFade } from '../lib/motion/transitions';

  let {
    x,
    y,
    zone,
    onPick,
    onClose,
  }: {
    x: number;
    y: number;
    zone: ZoneKind;
    onPick: (action: ItemAction) => void;
    onClose: () => void;
  } = $props();

  const ITEMS: { action: ItemAction; icon: IconName }[] = [
    { action: 'open', icon: 'image' },
    { action: 'download', icon: 'download' },
    { action: 'tag', icon: 'tag' },
    { action: 'move', icon: 'move' },
    { action: 'delete', icon: 'trash' },
  ];

  let menu = $state<HTMLUListElement>();

  $effect(() => {
    menu?.querySelector<HTMLElement>('[role="menuitem"]')?.focus();
  });

  function onKeydown(event: KeyboardEvent): void {
    const items = [...(menu?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [])];
    const index = items.indexOf(document.activeElement as HTMLElement);
    if (event.key === 'ArrowDown') items[(index + 1) % items.length]?.focus();
    else if (event.key === 'ArrowUp') items[(index - 1 + items.length) % items.length]?.focus();
    else if (event.key === 'Home') items[0]?.focus();
    else if (event.key === 'End') items.at(-1)?.focus();
    else if (event.key === 'Escape' || event.key === 'Tab') onClose();
    else return;
    event.preventDefault();
  }
</script>

<!-- Clicking outside closes the menu; keyboard users close it with Escape. -->
<div class="backdrop" role="presentation" onclick={onClose}></div>
<ul
  bind:this={menu}
  class="menu"
  role="menu"
  aria-label={t('menu.label')}
  style:left={`${x}px`}
  style:top={`${y}px`}
  onkeydown={onKeydown}
  transition:mFade
>
  {#each ITEMS as { action, icon } (action)}
    <li role="none">
      <button
        type="button"
        role="menuitem"
        tabindex="-1"
        class={{ danger: action === 'delete' }}
        onclick={() => onPick(action)}
      >
        <Icon name={icon} size={16} />
        {actionLabel(action, zone)}
      </button>
    </li>
  {/each}
</ul>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 30;
  }
  .menu {
    position: fixed;
    z-index: 31;
    min-width: 210px;
    margin: 0;
    padding: 4px;
    list-style: none;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.35);
  }
  button {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 8px 10px;
    border: 0;
    border-radius: var(--radius-s);
    background: none;
    text-align: left;
  }
  button:hover,
  button:focus-visible {
    background: var(--surface-3);
  }
  .danger {
    color: var(--danger);
  }
</style>
