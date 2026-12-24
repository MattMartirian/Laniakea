<script lang="ts" module>
  import type { IconName } from './Icon.svelte';

  export interface MenuItem {
    id: string;
    icon?: IconName;
    label: string;
    /** Marks the option that is on now. Items with this set behave as a one-of-many choice. */
    checked?: boolean;
    onselect: () => void;
  }

  export interface MenuGroup {
    /** Columns of the group's grid; one row when not given. */
    columns?: number;
    /** Only the icons show; each name appears as a tooltip after a moment (and is the accessible name). */
    iconOnly?: boolean;
    items: MenuItem[];
  }
</script>

<script lang="ts">
  /**
   * A player button that also hides more choices: a right click, a click with Ctrl held (or the context-menu key)
   * opens a small panel above it with the options as icons. Choosing one closes the panel. Escape closes it
   * and gives the focus back. The plain click still does the button's own job.
   */
  import Icon from './Icon.svelte';
  import { mRise } from '../lib/motion/transitions';
  import { tip } from '../lib/tooltip';
  import { t } from '../lib/i18n/index.svelte';

  let {
    icon,
    text,
    label,
    groups = [],
    align = 'center',
    below = false,
    active = false,
    pressed,
    onclick,
  }: {
    icon: IconName;
    /** A short value shown beside the icon: "5s", "1.5x". */
    text?: string;
    /** The accessible name and the tooltip. */
    label: string;
    groups?: MenuGroup[];
    /** Which edge of the button the panel lines up with. */
    align?: 'center' | 'end';
    /** Open under the button instead of above it (a button in a top bar). */
    below?: boolean;
    /** The button's own setting is on (a repeated section, a changed speed). */
    active?: boolean;
    pressed?: boolean;
    onclick: () => void;
  } = $props();

  let open = $state(false);
  let root = $state<HTMLDivElement>();
  let button = $state<HTMLButtonElement>();
  let panel = $state<HTMLDivElement>();

  const hasMenu = $derived(groups.some((g) => g.items.length > 0));

  function hide(refocus: boolean): void {
    open = false;
    if (refocus) button?.focus();
  }

  function items(): HTMLButtonElement[] {
    return panel ? [...panel.querySelectorAll<HTMLButtonElement>('[role^="menuitem"]')] : [];
  }

  // Opening puts the focus on the option that is on, or on the first one.
  $effect(() => {
    if (!open) return;
    queueMicrotask(() => {
      const list = items();
      (list.find((el) => el.getAttribute('aria-checked') === 'true') ?? list[0])?.focus();
    });
    const outside = (event: PointerEvent) => {
      if (root && !root.contains(event.target as Node)) open = false;
    };
    window.addEventListener('pointerdown', outside, true);
    return () => window.removeEventListener('pointerdown', outside, true);
  });

  function onPanelKey(event: KeyboardEvent): void {
    const list = items();
    const at = list.indexOf(document.activeElement as HTMLButtonElement);
    let next = -1;
    if (event.key === 'ArrowRight' || event.key === 'ArrowDown') next = (at + 1) % list.length;
    else if (event.key === 'ArrowLeft' || event.key === 'ArrowUp') next = (at - 1 + list.length) % list.length;
    else if (event.key === 'Home') next = 0;
    else if (event.key === 'End') next = list.length - 1;
    else if (event.key === 'Escape') {
      // Only the panel closes, not the viewer behind it.
      event.preventDefault();
      event.stopPropagation();
      hide(true);
      return;
    } else if (event.key === 'Tab') {
      hide(false);
      return;
    } else if (event.key === ' ' || event.key === 'Enter') {
      // These choose the focused option; the viewer's own Space (play) must not take them.
      event.stopPropagation();
      return;
    }
    if (next >= 0) {
      event.preventDefault();
      event.stopPropagation();
      list[next]?.focus();
    }
  }

  function choose(item: MenuItem): void {
    hide(true);
    item.onselect();
  }
</script>

<div
  class="slot"
  bind:this={root}
  role="presentation"
  oncontextmenu={(event) => {
    if (!hasMenu) return;
    event.preventDefault();
    open = !open;
  }}
>
  <button
    bind:this={button}
    class={['btn ghost control', { active, wide: text !== undefined, hasMenu }]}
    type="button"
    aria-label={label}
    title={hasMenu ? `${label} · ${t('viewer.moreOptions')}` : label}
    aria-pressed={pressed}
    aria-haspopup={hasMenu ? 'menu' : undefined}
    aria-expanded={hasMenu ? open : undefined}
    onclick={(event) => {
      // Ctrl + click is the right click for a mouse without one handy, or a hand already on the keyboard.
      if (hasMenu && event.ctrlKey) open = !open;
      else onclick();
    }}
  >
    <Icon name={icon} size={18} />
    {#if text !== undefined}<span class="text">{text}</span>{/if}
  </button>
  {#if open}
    <div
      class={['panel', align, { below }]}
      bind:this={panel}
      role="menu"
      tabindex="-1"
      aria-label={label}
      onkeydown={onPanelKey}
      transition:mRise={{ distance: below ? -8 : 8 }}
    >
      {#each groups as group, g (g)}
        <div class="group" style:--cols={group.columns ?? group.items.length}>
          {#each group.items as item (item.id)}
            <button
              class={['option', { on: item.checked, iconOnly: group.iconOnly }]}
              type="button"
              role={item.checked === undefined ? 'menuitem' : 'menuitemradio'}
              aria-checked={item.checked}
              aria-label={group.iconOnly ? item.label : undefined}
              onclick={() => choose(item)}
              {@attach group.iconOnly ? tip(item.label, 200) : undefined}
            >
              {#if item.icon}<Icon name={item.icon} size={20} />{/if}
              {#if !group.iconOnly}<span class="name">{item.label}</span>{/if}
            </button>
          {/each}
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .slot {
    position: relative;
    display: flex;
  }
  .control {
    position: relative;
    gap: 4px;
    min-width: 32px;
    height: 32px;
    padding: 0 6px;
    color: inherit;
    transition: color var(--m-micro) ease-out, background var(--m-micro) ease-out;
  }
  .control.active {
    color: var(--accent);
  }
  .text {
    font-size: 12.5px;
    font-variant-numeric: tabular-nums;
  }
  /* A tiny mark says there is more behind a right click, without drawing attention. */
  .hasMenu::after {
    content: '';
    position: absolute;
    right: 3px;
    bottom: 4px;
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: currentColor;
    opacity: 0.35;
  }
  .panel {
    position: absolute;
    bottom: calc(100% + 12px);
    z-index: 5;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 6px;
    background: var(--surface-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
    box-shadow: 0 10px 28px rgb(0 0 0 / 0.4);
    color: var(--text-1);
    --tail: 50%;
  }
  .panel.center {
    left: 50%;
    translate: -50% 0;
  }
  .panel.end {
    right: -6px;
    --tail: calc(100% - 22px);
  }
  .panel.below {
    bottom: auto;
    top: calc(100% + 12px);
  }
  .panel.below::after {
    bottom: auto;
    top: -6px;
    rotate: 225deg;
  }
  /* The tail points at the button that opened the panel. */
  .panel::after {
    content: '';
    position: absolute;
    left: var(--tail);
    bottom: -6px;
    width: 10px;
    height: 10px;
    translate: -50% 0;
    rotate: 45deg;
    background: var(--surface-3);
    border-right: 1px solid var(--border);
    border-bottom: 1px solid var(--border);
  }
  .group {
    display: grid;
    grid-template-columns: repeat(var(--cols), minmax(max-content, 1fr));
    gap: 2px;
  }
  .group + .group {
    padding-top: 4px;
    border-top: 1px solid var(--border);
  }
  .option {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    min-height: 44px;
    padding: 8px 12px 6px;
    border: 0;
    border-radius: var(--radius-m);
    background: transparent;
    color: inherit;
    font: inherit;
    cursor: pointer;
    transition: background var(--m-micro) ease-out, color var(--m-micro) ease-out;
  }
  .option:hover,
  .option:focus-visible {
    background: color-mix(in srgb, currentColor 10%, transparent);
    outline: none;
  }
  .option:focus-visible {
    box-shadow: 0 0 0 2px var(--accent);
  }
  .option.on {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .option.iconOnly {
    min-width: 44px;
    padding: 10px;
  }
  .name {
    font-size: 12.5px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
</style>
