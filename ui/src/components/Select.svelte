<script lang="ts">
  /**
   * A drop-down list in the look of the app's own menus, instead of the system one. The button shows the chosen
   * option (or `placeholder` when none matches); the list opens under it, or above when there is no room, and
   * keeps the chosen option marked. Keys: arrows move, Home and End jump, Enter or Space choose, Escape closes.
   * `dark` is for panels that are always dark whatever the theme, such as the equalizer.
   */
  import Icon from './Icon.svelte';
  import { mRise } from '../lib/motion/transitions';

  type Option = { value: string; label: string };

  let {
    value,
    options,
    label,
    placeholder = '',
    disabled = false,
    dark = false,
    compact = false,
    onchange,
  }: {
    value: string;
    options: Option[];
    label: string;
    placeholder?: string;
    disabled?: boolean;
    dark?: boolean;
    compact?: boolean;
    onchange: (value: string) => void;
  } = $props();

  let open = $state(false);
  let button = $state<HTMLButtonElement>();
  let list = $state<HTMLUListElement>();
  let active = $state(0);
  let place = $state({ left: 0, top: 0, width: 0, up: false });

  const current = $derived(options.find((o) => o.value === value));
  const id = `select-${Math.random().toString(36).slice(2, 8)}`;

  function show(): void {
    if (disabled || !button) return;
    const box = button.getBoundingClientRect();
    const room = window.innerHeight - box.bottom;
    const need = Math.min(options.length * 34 + 10, 320);
    const up = room < need + 12 && box.top > room;
    place = { left: box.left, top: up ? box.top - 6 : box.bottom + 6, width: box.width, up };
    active = Math.max(0, options.findIndex((o) => o.value === value));
    open = true;
  }

  function hide(refocus = true): void {
    open = false;
    if (refocus) button?.focus();
  }

  function choose(i: number): void {
    const option = options[i];
    hide();
    if (option && option.value !== value) onchange(option.value);
  }

  $effect(() => {
    if (!open) return;
    queueMicrotask(() => list?.querySelector<HTMLElement>('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' }));
    const outside = (event: PointerEvent) => {
      const target = event.target as Node;
      if (!button?.contains(target) && !list?.contains(target)) open = false;
    };
    const close = () => (open = false);
    // The list is placed with fixed coordinates, so a scroll anywhere else would leave it hanging: it closes. The
    // list's own scrolling (a long list) is what the user does inside it, and must not close it.
    const scrolled = (event: Event) => {
      if (event.target instanceof Node && list?.contains(event.target)) return;
      close();
    };
    window.addEventListener('pointerdown', outside, true);
    window.addEventListener('resize', close);
    window.addEventListener('scroll', scrolled, true);
    return () => {
      window.removeEventListener('pointerdown', outside, true);
      window.removeEventListener('resize', close);
      window.removeEventListener('scroll', scrolled, true);
    };
  });

  function key(event: KeyboardEvent): void {
    if (!open) {
      if (['ArrowDown', 'ArrowUp', 'Enter', ' '].includes(event.key)) {
        event.preventDefault();
        show();
      }
      return;
    }
    if (event.key === 'ArrowDown') active = (active + 1) % options.length;
    else if (event.key === 'ArrowUp') active = (active - 1 + options.length) % options.length;
    else if (event.key === 'Home') active = 0;
    else if (event.key === 'End') active = options.length - 1;
    else if (event.key === 'Enter' || event.key === ' ') choose(active);
    else if (event.key === 'Escape') {
      // Only the list closes, not the viewer or dialog behind it.
      event.stopPropagation();
      hide();
    } else if (event.key === 'Tab') {
      hide(false);
      return;
    } else return;
    event.preventDefault();
    if (event.key !== 'Escape') event.stopPropagation();
  }
</script>

<div class={['select', { dark, compact }]}>
  <button
    bind:this={button}
    type="button"
    class={['trigger', { open }]}
    role="combobox"
    aria-label={label}
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-controls={id}
    {disabled}
    onclick={() => (open ? hide(false) : show())}
    onkeydown={key}
  >
    <span class={['text', { placeholder: !current }]}>{current?.label ?? placeholder}</span>
    <span class="chevron" aria-hidden="true"><Icon name="chevron" size={14} /></span>
  </button>
  {#if open}
    <ul
      bind:this={list}
      {id}
      class={['list', { dark, up: place.up }]}
      role="listbox"
      aria-label={label}
      style:left="{place.left}px"
      style:top="{place.top}px"
      style:min-width="{place.width}px"
      in:mRise={{ distance: place.up ? -6 : 6 }}
    >
      {#each options as option, i (option.value)}
        <li
          role="option"
          aria-selected={option.value === value}
          class={{ active: i === active, chosen: option.value === value }}
          onpointerenter={() => (active = i)}
          onclick={() => choose(i)}
          onkeydown={key}
        >
          <span class="name">{option.label}</span>
          {#if option.value === value}<Icon name="check" size={14} />{/if}
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .select {
    display: block;
    min-width: 0;
    --s-bg: var(--surface-1);
    --s-pop: var(--surface-2);
    --s-line: var(--border);
    --s-text: var(--text);
    --s-dim: var(--text-2);
    --s-hover: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .select.dark {
    --s-bg: rgb(255 255 255 / 0.07);
    --s-line: rgb(255 255 255 / 0.12);
    --s-text: #e9ebf3;
    --s-dim: rgb(255 255 255 / 0.55);
  }
  .trigger {
    display: flex;
    align-items: center;
    gap: 10px;
    justify-content: space-between;
    width: 100%;
    min-width: 120px;
    height: 36px;
    padding: 0 10px 0 12px;
    border: 1px solid var(--s-line);
    border-radius: var(--radius-s);
    background: var(--s-bg);
    color: var(--s-text);
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: border-color var(--m-micro) ease-out, background var(--m-micro) ease-out;
  }
  .compact .trigger {
    height: 30px;
    min-width: 110px;
  }
  .trigger:hover:not(:disabled),
  .trigger.open {
    border-color: var(--accent);
  }
  .trigger:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .trigger:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }
  .text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .text.placeholder {
    color: var(--s-dim);
  }
  .chevron {
    display: grid;
    flex: none;
    color: var(--s-dim);
    rotate: 90deg;
    transition: rotate var(--m-micro) ease-out;
  }
  .open .chevron {
    rotate: -90deg;
  }
  .list {
    position: fixed;
    z-index: 90;
    max-height: 320px;
    margin: 0;
    padding: 4px;
    overflow-y: auto;
    list-style: none;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    background: var(--surface-2);
    color: var(--text);
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.35);
    scrollbar-width: thin;
  }
  .list.up {
    translate: 0 -100%;
  }
  .list.dark {
    border-color: rgb(255 255 255 / 0.12);
    background: #12151f;
    color: #e9ebf3;
  }
  li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 7px 10px;
    border-radius: var(--radius-s);
    cursor: pointer;
    white-space: nowrap;
  }
  li.active {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
  }
  li.chosen {
    color: var(--accent);
    font-weight: 600;
  }
</style>
