<script lang="ts">
  /**
   * Prototype-only "Test" tab: switches the whole screen layout live so the
   * owner can compare them with the same data. Sits as a slim tab on the
   * right edge, faded until hovered or focused, so it stays out of the way.
   */
  import Icon from './Icon.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { layout, type LayoutId } from '../lib/state/layout.svelte';
  import { mRise } from '../lib/motion/transitions';

  let { available }: { available: LayoutId[] } = $props();

  let open = $state(false);
  let button = $state<HTMLButtonElement>();
  let menu = $state<HTMLDivElement>();

  $effect(() => {
    if (open && menu) menu.querySelector<HTMLElement>('[aria-checked="true"]')?.focus();
  });

  function close(returnFocus = true): void {
    open = false;
    if (returnFocus) button?.focus();
  }

  function choose(id: LayoutId): void {
    layout.set(id);
    close();
  }

  function onKeydown(event: KeyboardEvent): void {
    const items = [...(menu?.querySelectorAll<HTMLElement>('[role="menuitemradio"]') ?? [])];
    const index = items.indexOf(document.activeElement as HTMLElement);
    if (event.key === 'ArrowDown') items[(index + 1) % items.length]?.focus();
    else if (event.key === 'ArrowUp') items[(index - 1 + items.length) % items.length]?.focus();
    else if (event.key === 'Home') items[0]?.focus();
    else if (event.key === 'End') items.at(-1)?.focus();
    else if (event.key === 'Escape') close();
    else if (event.key === 'Tab') close(false);
    else return;
    event.preventDefault();
  }
</script>

<div class={['switcher', { open }]}>
  <button
    bind:this={button}
    class="tab"
    type="button"
    aria-haspopup="menu"
    aria-expanded={open}
    onclick={() => (open ? close() : (open = true))}
  >
    <span class="badge">{t('test.button')}</span>
    {t(`layout.${layout.id}.name`)}
    <Icon name="chevron" size={12} />
  </button>

  {#if open}
    <div class="backdrop" role="presentation" onclick={() => close(false)}></div>
    <!-- svelte-ignore a11y_interactive_supports_focus (focus moves to the items) -->
    <!-- The outer box positions the menu; the inner one animates, so the two transforms never clash. -->
    <div class="menu-pos">
      <div
        bind:this={menu}
        class="menu"
        role="menu"
        aria-label={t('test.title')}
        onkeydown={onKeydown}
        transition:mRise
      >
        <p class="hint">{t('test.hint')}</p>
        {#each available as id (id)}
          <button
            type="button"
            role="menuitemradio"
            aria-checked={layout.id === id}
            tabindex="-1"
            class="item"
            onclick={() => choose(id)}
          >
            <span class="check" aria-hidden="true">
              {#if layout.id === id}<Icon name="check" size={14} />{/if}
            </span>
            <span class="text">
              <span class="name">{t(`layout.${id}.name`)}</span>
              <span class="idea">{t(`layout.${id}.idea`)}</span>
            </span>
          </button>
        {/each}
      </div>
    </div>
  {/if}
</div>

<style>
  .switcher {
    position: fixed;
    top: 50%;
    right: 0;
    z-index: 90;
    transform: translateY(-50%);
  }
  .tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    width: 22px;
    padding: 4px 0 10px;
    writing-mode: vertical-rl;
    border: 1px solid var(--border);
    border-right: 0;
    border-radius: var(--radius-m) 0 0 var(--radius-m);
    background: var(--surface-2);
    color: var(--text-2);
    font-size: 12px;
    opacity: 0.55;
    cursor: pointer;
    transition: opacity var(--m-micro) ease-out;
  }
  .tab:hover,
  .tab:focus-visible,
  .open .tab {
    opacity: 1;
  }
  .tab :global(svg) {
    transform: rotate(180deg);
  }
  .badge {
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--warning);
    color: var(--surface-1);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .backdrop {
    position: fixed;
    inset: 0;
  }
  .menu-pos {
    position: absolute;
    top: 50%;
    right: 28px;
    transform: translateY(-50%);
  }
  .menu {
    width: min(360px, calc(100vw - 40px));
    padding: 6px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.4);
  }
  .hint {
    margin: 4px 8px 8px;
    font-size: 12px;
    color: var(--text-3);
  }
  .item {
    display: flex;
    gap: 8px;
    width: 100%;
    padding: 8px;
    border: 0;
    border-radius: var(--radius-s);
    background: none;
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }
  .item:hover,
  .item:focus-visible {
    background: var(--surface-3);
    outline: none;
  }
  .check {
    display: inline-flex;
    flex: none;
    width: 16px;
    padding-top: 2px;
    color: var(--accent);
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .name {
    font-weight: 600;
  }
  .idea {
    font-size: 12px;
    color: var(--text-2);
  }
</style>
