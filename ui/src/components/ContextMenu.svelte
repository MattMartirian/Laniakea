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
  import { tick } from 'svelte';

  const ITEMS = '[role^="menuitem"]';

  let menu = $state<HTMLUListElement>();
  let width = $state(0);
  let height = $state(0);
  /** The entry whose submenu is open. */
  let subOpen = $state<number | null>(null);
  let subMenu = $state<HTMLUListElement>();
  let subWidth = $state(0);
  let subHeight = $state(0);
  let subAnchor = $state<HTMLElement>();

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
  $effect(() => {
    if (!current) subOpen = null;
  });

  const subActions = $derived.by(() => {
    if (subOpen === null || !current) return [];
    const parent = entries[subOpen];
    return (parent?.submenu?.(current.ctx) ?? []).filter((a) => a.available?.(current.ctx) ?? true);
  });
  // The submenu sits at the right of its entry, or at the left when the window has no room there.
  const subPlace = $derived.by(() => {
    if (!subAnchor || !menu) return { left: 0, top: 0 };
    const row = subAnchor.getBoundingClientRect();
    const box = menu.getBoundingClientRect();
    const room = window.innerWidth - box.right - 8;
    const x = room >= subWidth ? box.right - 2 : Math.max(8, box.left - subWidth + 2);
    return { left: x, top: Math.max(8, Math.min(row.top - 5, window.innerHeight - subHeight - 8)) };
  });

  function openSub(index: number, anchor: HTMLElement, focusFirst = false): void {
    subOpen = index;
    subAnchor = anchor;
    if (focusFirst) void tick().then(() => subMenu?.querySelector<HTMLElement>(ITEMS)?.focus());
  }

  function onKeydown(event: KeyboardEvent): void {
    const items = [...(menu?.querySelectorAll<HTMLElement>(ITEMS) ?? [])];
    const index = items.indexOf(document.activeElement as HTMLElement);
    const inSub = subMenu?.contains(document.activeElement) ?? false;
    if (event.key === 'ArrowRight' && !inSub && subOpen === null) {
      const at = entries[index];
      if (at?.submenu) {
        openSub(index, document.activeElement as HTMLElement, true);
        event.preventDefault();
      }
      return;
    }
    if ((event.key === 'ArrowLeft' || event.key === 'Escape') && inSub) {
      const back = subOpen;
      subOpen = null;
      if (back !== null) menu?.querySelectorAll<HTMLElement>(ITEMS)[back]?.focus();
      event.preventDefault();
      return;
    }
    if (inSub) {
      const subs = [...(subMenu?.querySelectorAll<HTMLElement>(ITEMS) ?? [])];
      const at = subs.indexOf(document.activeElement as HTMLElement);
      if (event.key === 'ArrowDown') subs[(at + 1) % subs.length]?.focus();
      else if (event.key === 'ArrowUp') subs[(at - 1 + subs.length) % subs.length]?.focus();
      else if (event.key === 'Tab') contextMenu.close();
      else return;
      event.preventDefault();
      return;
    }
    if (event.key === 'ArrowDown') items[(index + 1) % items.length]?.focus();
    else if (event.key === 'ArrowUp') items[(index - 1 + items.length) % items.length]?.focus();
    else if (event.key === 'Home') items[0]?.focus();
    else if (event.key === 'End') items.at(-1)?.focus();
    else if (event.key === 'Escape' || event.key === 'Tab') contextMenu.close();
    else return;
    event.preventDefault();
  }

  function runSub(action: MenuAction): void {
    const ctx = current?.ctx;
    contextMenu.close();
    if (ctx) action.run(ctx);
  }

  function run(index: number): void {
    const action = entries[index];
    const ctx = current?.ctx;
    if (action?.submenu) {
      const row = menu?.querySelectorAll<HTMLElement>(ITEMS)[index];
      if (row) openSub(index, row, true);
      return;
    }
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
          class={{ danger: action.danger, parent: action.submenu !== undefined && subOpen === i }}
          aria-haspopup={action.submenu ? 'menu' : undefined}
          aria-expanded={action.submenu ? subOpen === i : undefined}
          onclick={() => run(i)}
          onpointerenter={(e) => {
            if (action.submenu) openSub(i, e.currentTarget);
            else subOpen = null;
          }}
        >
          <Icon name={action.icon} size={16} />
          {action.label(current.ctx)}
          {#if action.checked?.(current.ctx)}<span class="tick"><Icon name="check" size={14} /></span>{/if}
          {#if action.submenu}<span class="tick more"><Icon name="chevron" size={14} /></span>{/if}
        </button>
      </li>
    {/each}
  </ul>
  {#if subOpen !== null && subActions.length > 0}
    <ul
      bind:this={subMenu}
      bind:offsetWidth={subWidth}
      bind:offsetHeight={subHeight}
      class="menu sub"
      role="menu"
      aria-label={entries[subOpen]?.label(current.ctx)}
      style:left={`${subPlace.left}px`}
      style:top={`${subPlace.top}px`}
      onkeydown={onKeydown}
      transition:mFade
    >
      {#each subActions as action (action.id)}
        <li role="none">
          <button type="button" role="menuitem" tabindex="-1" onclick={() => runSub(action)}>
            <Icon name={action.icon} size={16} />
            {action.label(current.ctx)}
          </button>
        </li>
      {/each}
    </ul>
  {/if}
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
  .parent {
    background: var(--surface-3);
  }
  .more {
    color: var(--text-3);
  }
  .sub {
    z-index: 62;
  }
</style>
