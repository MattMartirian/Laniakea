<script lang="ts">
  /**
   * Sort order and view switcher. A click sets the choice for the open
   * folder; a right-click (or Shift+F10) on a choice offers to apply it to
   * this folder only or to every folder under it as well. The sort list is
   * our own menu so its options can take a right-click. In layouts that list
   * subfolders among the items, it also says where they go.
   */
  import Icon from './Icon.svelte';
  import TypeFilter from './TypeFilter.svelte';
  import type { SortKey } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import type { MenuAction } from '../lib/menu-actions';
  import { contextMenu } from '../lib/state/contextmenu.svelte';
  import { DEVTOOLS } from '../lib/devtools';
  import { galaxy } from '../lib/state/galaxy.svelte';
  import { SORT_KEYS, VIEW_MODES, view, type Field, type FolderPlacement, type Subitems, type ViewMode } from '../lib/state/view.svelte';
  import { mFade } from '../lib/motion/transitions';

  /** Adds where subfolders go to the sort menu. */
  let { folderOptions = false, compact = false }: { folderOptions?: boolean; compact?: boolean } = $props();

  // In a narrow bar the five views fold into one button that shows the chosen one.
  let modeOpen = $state(false);
  let modeTrigger = $state<HTMLButtonElement>();
  let modeList = $state<HTMLDivElement>();
  $effect(() => {
    if (!compact) modeOpen = false;
  });
  $effect(() => {
    if (modeOpen) modeList?.querySelector<HTMLElement>('[aria-checked=true]')?.focus();
  });

  function chooseMode(mode: ViewMode): void {
    galaxy.demo = false;
    view.setMode(mode);
    modeOpen = false;
    modeTrigger?.focus();
  }

  function onModeKey(event: KeyboardEvent): void {
    const items = [...(modeList?.querySelectorAll<HTMLElement>('[role=menuitemradio]') ?? [])];
    const at = items.indexOf(document.activeElement as HTMLElement);
    if (event.key === 'Escape') {
      modeOpen = false;
      modeTrigger?.focus();
    } else if (event.key === 'ArrowDown') items[(at + 1) % items.length]?.focus();
    else if (event.key === 'ArrowUp') items[(at - 1 + items.length) % items.length]?.focus();
    else if (event.key === 'Tab') modeOpen = false;
    else return;
    if (event.key !== 'Tab') event.preventDefault();
  }

  type Value = SortKey | ViewMode | FolderPlacement | Subitems;
  interface Option {
    id: string;
    role: 'menuitemradio' | 'menuitemcheckbox';
    label: string;
    checked: boolean;
    /** What a right-click applies to this folder or the ones under it. */
    field: Field;
    value: Value;
    choose: () => void;
  }

  const sortOptions = $derived([
    ...SORT_KEYS.map(
      (key): Option => ({
        id: key,
        role: 'menuitemradio',
        label: t(`view.sort.${key}`),
        checked: view.ordering === key,
        field: 'sort',
        value: key,
        choose: () => choose(() => view.setSort(key)),
      }),
    ),
    // Not a stored order: each choice is a fresh shuffle, so there is no folder to apply it to.
    {
      id: 'shuffle',
      role: 'menuitemradio',
      label: t('view.sort.shuffle'),
      checked: view.ordering === 'shuffle',
      field: 'sort',
      value: 'newest',
      choose: () => choose(() => view.shuffle()),
    } satisfies Option,
  ]);
  const placements = $derived(
    (['first', 'last'] as const).map(
      (value): Option => ({
        id: value,
        role: 'menuitemradio',
        label: t(`view.folders.${value}`),
        checked: view.folders === value,
        field: 'folders',
        value,
        choose: () => choose(() => view.setFolders(value)),
      }),
    ),
  );
  const showFolders = $derived<Option>({
    id: 'show-folders',
    role: 'menuitemcheckbox',
    label: t('view.folders.show'),
    checked: view.folders !== 'none',
    field: 'folders',
    value: view.folders,
    // Stays open, so the effect shows next to the box.
    choose: () => view.toggleFolders(),
  });
  const showSubitems = $derived<Option>({
    id: 'show-subitems',
    role: 'menuitemcheckbox',
    label: t('view.subitems.show'),
    checked: view.subitems === 'on',
    field: 'subitems',
    value: view.subitems === 'on' ? 'on' : 'off',
    choose: () => view.toggleSubitems(),
  });
  const options = $derived(
    folderOptions ? [...sortOptions, ...placements, showFolders, showSubitems] : sortOptions,
  );

  let open = $state(false);
  let active = $state(0);
  let trigger = $state<HTMLButtonElement>();
  let list = $state<HTMLUListElement>();

  function applyMenu(x: number, y: number, field: Field, value: Value): void {
    const choice = t(`view.${field}.${value}`);
    const action = (id: string, icon: MenuAction['icon'], below: boolean): MenuAction => ({
      id,
      icon,
      label: () => t(`view.apply.${id}`),
      run: () => view.apply(field, value, below),
    });
    // The folder choices already read as an instruction ("Show folders first").
    const label = field === 'folders' || field === 'subitems' ? choice : t('view.apply.label', { choice });
    contextMenu.openActions(x, y, label, [
      action('here', 'folder', false),
      action('below', 'down', true),
    ]);
  }

  /** Right-click, or Shift+F10 / the Menu key from the keyboard. */
  function onMenu(event: MouseEvent, field: Field, value: Value): void {
    event.preventDefault();
    event.stopPropagation();
    open = false;
    applyMenu(event.clientX, event.clientY, field, value);
  }

  function menuKey(event: KeyboardEvent): boolean {
    return event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10');
  }

  function openAt(element: HTMLElement, field: Field, value: Value): void {
    const rect = element.getBoundingClientRect();
    open = false;
    applyMenu(rect.left, rect.bottom, field, value);
  }

  function toggle(): void {
    open = !open;
    active = Math.max(0, [...SORT_KEYS, 'shuffle'].indexOf(view.ordering));
  }

  function choose(set: () => void): void {
    set();
    open = false;
    trigger?.focus();
  }

  $effect(() => {
    if (open) list?.focus();
  });

  function onListKey(event: KeyboardEvent): void {
    const option = options[active];
    if (menuKey(event)) {
      const element = document.getElementById(`sort-opt-${option.id}`);
      if (element && option.id !== 'shuffle') openAt(element, option.field, option.value);
    } else if (event.key === 'ArrowDown') active = Math.min(active + 1, options.length - 1);
    else if (event.key === 'ArrowUp') active = Math.max(active - 1, 0);
    else if (event.key === 'Home') active = 0;
    else if (event.key === 'End') active = options.length - 1;
    else if ((event.key === 'Enter' || event.key === ' ')) option.choose();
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
      aria-haspopup="menu"
      aria-expanded={open}
      aria-controls="sort-list"
      title={`${t('view.sort')}: ${t(`view.sort.${view.ordering}`)}`}
      aria-label={`${t('view.sort')}: ${t(`view.sort.${view.ordering}`)}`}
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
      <span class="caret"><Icon name="chevron" size={14} /></span>
    </button>
    {#if open}
      <div class="backdrop" role="presentation" onclick={() => (open = false)}></div>
      <ul
        bind:this={list}
        id="sort-list"
        class="list"
        role="menu"
        tabindex="-1"
        aria-label={t('view.sort')}
        aria-activedescendant={`sort-opt-${options[active].id}`}
        onkeydown={onListKey}
        transition:mFade
      >
        {#each options as option, i (option.id)}
          {#if i === sortOptions.length}<li class="line" role="separator"></li>{/if}
          <!-- svelte-ignore a11y_click_events_have_key_events (the menu handles keys) -->
          <li
            id={`sort-opt-${option.id}`}
            role={option.role}
            aria-checked={option.checked}
            class={{ active: i === active, on: option.checked }}
            onclick={option.choose}
            onpointermove={() => (active = i)}
            oncontextmenu={(e) => (option.id === 'shuffle' ? e.preventDefault() : onMenu(e, option.field, option.value))}
          >
            <span class={['tick', { box: option.role === 'menuitemcheckbox' }]}>
              {#if option.checked}<Icon name="check" size={option.role === 'menuitemcheckbox' ? 12 : 14} />{/if}
            </span>
            {option.label}
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  <TypeFilter />

  {#if DEVTOOLS}
  <div class="modes">
    <button
      class={['mode', { on: galaxy.demo }]}
      type="button"
      aria-pressed={galaxy.demo}
      title={t('galaxy.demo')}
      aria-label={t('galaxy.demo')}
      onclick={() => (galaxy.demo = !galaxy.demo)}
    >
      <Icon name="sparkles" size={16} />
    </button>
  </div>
  {/if}

  {#if compact}
    <div class="sort">
      <button
        bind:this={modeTrigger}
        class="sort-button"
        type="button"
        aria-haspopup="menu"
        aria-expanded={modeOpen}
        title={`${t('view.mode')}: ${t(`view.mode.${view.mode}`)}`}
        aria-label={`${t('view.mode')}: ${t(`view.mode.${view.mode}`)}`}
        onclick={() => (modeOpen = !modeOpen)}
      >
        <Icon name={galaxy.demo ? 'sparkles' : view.mode} size={16} />
        <span class="caret"><Icon name="chevron" size={14} /></span>
      </button>
      {#if modeOpen}
        <div class="backdrop" role="presentation" onclick={() => (modeOpen = false)}></div>
        <div bind:this={modeList} class="list mode-list" role="menu" tabindex="-1" aria-label={t('view.mode')} onkeydown={onModeKey} transition:mFade>
          {#each VIEW_MODES as mode (mode)}
            <button
              type="button"
              role="menuitemradio"
              aria-checked={view.mode === mode && !galaxy.demo}
              class={['mode-item', { on: view.mode === mode && !galaxy.demo }]}
              onclick={() => chooseMode(mode)}
            >
              <Icon name={mode} size={16} />
              {t(`view.mode.${mode}`)}
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {:else}
  <div class="modes" role="radiogroup" aria-label={t('view.mode')}>
    {#each VIEW_MODES as mode (mode)}
      <button
        type="button"
        role="radio"
        class={['mode', { on: view.mode === mode }]}
        aria-checked={view.mode === mode}
        title={t(`view.mode.${mode}`)}
        aria-label={t(`view.mode.${mode}`)}
        onclick={() => {
          galaxy.demo = false;
          view.setMode(mode);
        }}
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
  {/if}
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
  .box {
    align-items: center;
    justify-content: center;
    height: 14px;
    border: 1px solid var(--text-3);
    border-radius: 3px;
  }
  .list .line {
    height: 1px;
    margin: 4px 6px;
    padding: 0;
    border-radius: 0;
    background: var(--border);
    cursor: default;
  }
  .modes {
    display: inline-flex;
    align-items: center;
    height: 32px;
    padding: 2px;
    border: 1px solid var(--border);
    border-radius: var(--radius-s);
  }
  .mode-list {
    display: flex;
    flex-direction: column;
    min-width: 150px;
  }
  .mode-item {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 7px 10px;
    border: 0;
    border-radius: var(--radius-s);
    background: none;
    color: var(--text-2);
    font: inherit;
    font-size: 13px;
    text-align: left;
    cursor: pointer;
  }
  .mode-item:hover,
  .mode-item:focus-visible {
    background: var(--surface-3);
    color: var(--text);
    outline: none;
  }
  .mode-item.on {
    color: var(--text);
    box-shadow: inset 2px 0 0 var(--accent);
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
