<script lang="ts">
  /**
   * Custom right-click menu (WAI-ARIA menu pattern). Arrow keys move,
   * Enter runs, Escape or Tab closes and focus returns where it was.
   */
  import Icon from './Icon.svelte';
  import { MENU_ACTIONS, type MenuAction } from '../lib/menu-actions';
  import { t } from '../lib/i18n/index.svelte';
  import { contextMenu } from '../lib/state/contextmenu.svelte';
  import { menus } from '../lib/state/menus.svelte';
  import { mFade } from '../lib/motion/transitions';

  const ITEMS = '[role^="menuitem"]';

  let menu = $state<HTMLUListElement>();
  let width = $state(0);
  let height = $state(0);

  const current = $derived(contextMenu.current);
  const entries = $derived.by(() => {
    if (!current) return [];
    if (current.actions) return current.actions;
    const byId = new Map(MENU_ACTIONS[current.target].map((a) => [a.id, a]));
    return menus.config[current.target]
      .filter((e) => e.enabled)
      .map((e) => byId.get(e.id))
      .filter((a): a is MenuAction => a !== undefined && (a.available?.(current.ctx) ?? true));
  });

  // Keep the menu inside the window.
  const left = $derived(current ? Math.max(8, Math.min(current.x, window.innerWidth - width - 8)) : 0);
  const top = $derived(current ? Math.max(8, Math.min(current.y, window.innerHeight - height - 8)) : 0);

  $effect(() => {
    if (current && menu) menu.querySelector<HTMLElement>(ITEMS)?.focus();
  });

  function onKeydown(event: KeyboardEvent): void {
    const items = [...(menu?.querySelectorAll<HTMLElement>(ITEMS) ?? [])];
    const index = items.indexOf(document.activeElement as HTMLElement);
    if (event.key === 'ArrowDown') items[(index + 1) % items.length]?.focus();
    else if (event.key === 'ArrowUp') items[(index - 1 + items.length) % items.length]?.focus();
    else if (event.key === 'Home') items[0]?.focus();
    else if (event.key === 'End') items.at(-1)?.focus();
    else if (event.key === 'Escape' || event.key === 'Tab') contextMenu.close();
    else return;
    event.preventDefault();
  }

  function run(index: number): void {
    const action = entries[index];
    const ctx = current?.ctx;
    contextMenu.close();
    if (action && ctx) action.run(ctx);
  }
</script>

{#if current && entries.length > 0}
  <!-- Clicking or right-clicking outside closes the menu. -->
  <div
    class="backdrop"
    role="presentation"
    onclick={() => contextMenu.close()}
    oncontextmenu={(e) => {
      e.preventDefault();
      contextMenu.close();
    }}
  ></div>
  <ul
    bind:this={menu}
    bind:offsetWidth={width}
    bind:offsetHeight={height}
    class="menu"
    role="menu"
    aria-label={current.label ?? t(`menu.target.${current.target}`)}
    style:left={`${left}px`}
    style:top={`${top}px`}
    onkeydown={onKeydown}
    transition:mFade
  >
    {#each entries as action, i (action.id)}
      <li role="none">
        <button
          type="button"
          role={action.checked ? 'menuitemcheckbox' : 'menuitem'}
          aria-checked={action.checked ? action.checked(current.ctx) : undefined}
          tabindex="-1"
          class={{ danger: action.danger }}
          onclick={() => run(i)}
        >
          <Icon name={action.icon} size={16} />
          {action.label(current.ctx)}
          {#if action.checked?.(current.ctx)}<span class="tick"><Icon name="check" size={14} /></span>{/if}
        </button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 60;
  }
  .menu {
    position: fixed;
    z-index: 61;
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
  .tick {
    display: inline-flex;
    margin-left: auto;
    padding-left: 16px;
    color: var(--accent);
  }
  button:hover,
  button:focus-visible {
    background: var(--surface-3);
    outline: none;
  }
  .danger {
    color: var(--danger);
  }
</style>
