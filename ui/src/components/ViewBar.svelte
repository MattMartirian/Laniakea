<script lang="ts">
  /**
   * Sort order and view switcher. A click sets the choice for the open
   * folder; a right-click (or Shift+F10) on a choice offers to apply it to
   * this folder only or to every folder under it as well. The sort list is
   * our own listbox so its options can take a right-click.
   */
  import Icon from './Icon.svelte';
  import type { SortKey } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import type { MenuAction } from '../lib/menu-actions';
  import { contextMenu } from '../lib/state/contextmenu.svelte';
  import { SORT_KEYS, VIEW_MODES, view, type ViewMode } from '../lib/state/view.svelte';
  import { mFade } from '../lib/motion/transitions';

  let open = $state(false);
  let active = $state(0);
  let trigger = $state<HTMLButtonElement>();
  let list = $state<HTMLUListElement>();

  function applyMenu(x: number, y: number, field: 'sort' | 'mode', value: SortKey | ViewMode): void {
    const choice = t(`view.${field}.${value}`);
    const action = (id: string, icon: MenuAction['icon'], below: boolean): MenuAction => ({
      id,
      icon,
      label: () => t(`view.apply.${id}`),
      run: () => view.apply(field, value, below),
    });
    contextMenu.openActions(x, y, t('view.apply.label', { choice }), [
      action('here', 'folder', false),
      action('below', 'down', true),
    ]);
  }

  /** Right-click, or Shift+F10 / the Menu key from the keyboard. */
  function onMenu(event: MouseEvent, field: 'sort' | 'mode', value: SortKey | ViewMode): void {
    event.preventDefault();
    event.stopPropagation();
    open = false;
    applyMenu(event.clientX, event.clientY, field, value);
  }

  function menuKey(event: KeyboardEvent): boolean {
    return event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10');
  }

  function openAt(element: HTMLElement, field: 'sort' | 'mode', value: SortKey | ViewMode): void {
    const rect = element.getBoundingClientRect();
    open = false;
    applyMenu(rect.left, rect.bottom, field, value);
  }

  function toggle(): void {
    open = !open;
    active = Math.max(0, SORT_KEYS.indexOf(view.sort));
  }

  function choose(key: SortKey): void {
    view.setSort(key);
    open = false;
    trigger?.focus();
  }

  $effect(() => {
    if (open) list?.focus();
  });

  function onListKey(event: KeyboardEvent): void {
    const key = SORT_KEYS[active];
    if (menuKey(event) && key) {
      const option = list?.querySelectorAll<HTMLElement>('[role="option"]')[active];
      if (option) openAt(option, 'sort', key);
    } else if (event.key === 'ArrowDown') active = Math.min(active + 1, SORT_KEYS.length - 1);
    else if (event.key === 'ArrowUp') active = Math.max(active - 1, 0);
    else if (event.key === 'Home') active = 0;
    else if (event.key === 'End') active = SORT_KEYS.length - 1;
    else if ((event.key === 'Enter' || event.key === ' ') && key) choose(key);
    else if (event.key === 'Escape' || event.key === 'Tab') {
      open = false;
      if (event.key === 'Escape') trigger?.focus();
      if (event.key === 'Tab') return;
    } else return;
    event.preventDefault();
  }
</script>

<div class="viewbar">
  <div class="sort">
    <button
      bind:this={trigger}
      class="sort-button"
      type="button"
      aria-haspopup="listbox"
      aria-expanded={open}
      aria-controls="sort-list"
      aria-label={`${t('view.sort')}: ${t(`view.sort.${view.sort}`)}`}
      onclick={toggle}
      oncontextmenu={(e) => onMenu(e, 'sort', view.sort)}
      onkeydown={(e) => {
        if (menuKey(e)) {
          e.preventDefault();
          openAt(e.currentTarget, 'sort', view.sort);
        } else if (e.key === 'ArrowDown') {
          e.preventDefault();
          toggle();
        }
      }}
    >
      <Icon name="sort" size={16} />
      <span>{t(`view.sort.${view.sort}`)}</span>
      <span class="caret"><Icon name="chevron" size={14} /></span>
    </button>
    {#if open}
      <div class="backdrop" role="presentation" onclick={() => (open = false)}></div>
      <ul
        bind:this={list}
        id="sort-list"
        class="list"
        role="listbox"
        tabindex="-1"
        aria-label={t('view.sort')}
        aria-activedescendant={`sort-opt-${SORT_KEYS[active]}`}
        onkeydown={onListKey}
        transition:mFade
      >
        {#each SORT_KEYS as key, i (key)}
          <!-- svelte-ignore a11y_click_events_have_key_events (the listbox handles keys) -->
          <li
            id={`sort-opt-${key}`}
            role="option"
            aria-selected={view.sort === key}
            class={{ active: i === active, on: view.sort === key }}
            onclick={() => choose(key)}
            onpointermove={() => (active = i)}
            oncontextmenu={(e) => onMenu(e, 'sort', key)}
          >
            <span class="tick">{#if view.sort === key}<Icon name="check" size={14} />{/if}</span>
            {t(`view.sort.${key}`)}
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  <div class="modes" role="radiogroup" aria-label={t('view.mode')}>
    {#each VIEW_MODES as mode (mode)}
      <button
        type="button"
        role="radio"
        class={['mode', { on: view.mode === mode }]}
        aria-checked={view.mode === mode}
        title={t(`view.mode.${mode}`)}
        aria-label={t(`view.mode.${mode}`)}
        onclick={() => view.setMode(mode)}
        oncontextmenu={(e) => onMenu(e, 'mode', mode)}
        onkeydown={(e) => {
          if (menuKey(e)) {
            e.preventDefault();
            openAt(e.currentTarget, 'mode', mode);
          }
        }}
      >
        <Icon name={mode} size={16} />
      </button>
    {/each}
  </div>
</div>

<style>
  .viewbar {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-left: auto;
  }
  .sort {
    position: relative;
  }
  .sort-button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius-s);
    background: none;
    color: var(--text-2);
    font: inherit;
    font-size: 13px;
    white-space: nowrap;
    cursor: pointer;
  }
  .sort-button:hover,
  .sort-button[aria-expanded='true'] {
    color: var(--text);
    border-color: var(--text-3);
  }
  .caret {
    display: inline-flex;
    rotate: 90deg;
  }
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 50;
  }
  .list {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    z-index: 51;
    min-width: 100%;
    margin: 0;
    padding: 4px;
    list-style: none;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.35);
    outline: none;
  }
  .list li {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 7px 10px 7px 6px;
    border-radius: var(--radius-s);
    font-size: 13px;
    white-space: nowrap;
    cursor: pointer;
  }
  .list li.active {
    background: var(--surface-3);
  }
  .list li.on {
    color: var(--text);
  }
  .tick {
    display: inline-flex;
    width: 14px;
    color: var(--accent);
  }
  .modes {
    display: inline-flex;
    align-items: center;
    height: 32px;
    padding: 2px;
    border: 1px solid var(--border);
    border-radius: var(--radius-s);
  }
  .mode {
    display: inline-flex;
    align-items: center;
    height: 26px;
    padding: 0 7px;
    border: 0;
    border-radius: 4px;
    background: none;
    color: var(--text-3);
    transition: background-color var(--m-micro) ease-out;
  }
  .mode:hover {
    color: var(--text);
  }
  .mode.on {
    background: var(--surface-3);
    color: var(--text);
  }
</style>
