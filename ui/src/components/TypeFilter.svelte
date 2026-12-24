<script lang="ts">
  /**
   * Which kinds of file the listing shows: one toggle per kind, built from the list in file-types.ts. The button
   * is only an icon; a dot on it says something is hidden, and the menu has a quick "show all". The choice is
   * kept between sessions and applies to every folder, search and layout.
   */
  import Icon from './Icon.svelte';
  import { FILE_TYPES } from '../lib/file-types';
  import { t } from '../lib/i18n/index.svelte';
  import { settings } from '../lib/state/settings.svelte';
  import { mFade } from '../lib/motion/transitions';

  // Roles as values, as the sort menu does, since the menu itself handles the keys.
  const CHECK = 'menuitemcheckbox';
  const ITEM = 'menuitem';

  let open = $state(false);
  let active = $state(0);
  let trigger = $state<HTMLButtonElement>();
  let list = $state<HTMLUListElement>();

  const hidden = $derived(settings.hiddenTypes);
  /** The toggles, then "show all" (only when something is hidden). */
  const count = $derived(FILE_TYPES.length + (hidden.length > 0 ? 1 : 0));

  function toggle(): void {
    open = !open;
    active = 0;
  }

  function close(focus = true): void {
    open = false;
    if (focus) trigger?.focus();
  }

  function choose(index: number): void {
    const def = FILE_TYPES[index];
    if (def) settings.setTypeHidden(def.id, !hidden.includes(def.id));
    else settings.showAllTypes();
    // The menu stays open so several kinds can be toggled; "show all" closes it.
    if (!def) close();
  }

  $effect(() => {
    if (open) list?.focus();
  });

  function onKey(event: KeyboardEvent): void {
    if (event.key === 'ArrowDown') active = Math.min(active + 1, count - 1);
    else if (event.key === 'ArrowUp') active = Math.max(active - 1, 0);
    else if (event.key === 'Home') active = 0;
    else if (event.key === 'End') active = count - 1;
    else if (event.key === 'Enter' || event.key === ' ') choose(active);
    else if (event.key === 'Escape') close();
    else if (event.key === 'Tab') close(false);
    else return;
    event.preventDefault();
  }

  const label = $derived(hidden.length > 0 ? t('types.filtered', { count: hidden.length }) : t('types.title'));
</script>

<div class="types">
  <button
    bind:this={trigger}
    class={['trigger', { on: hidden.length > 0 }]}
    type="button"
    aria-haspopup="menu"
    aria-expanded={open}
    aria-controls="types-list"
    title={label}
    aria-label={label}
    onclick={toggle}
    onkeydown={(e) => {
      if (e.key === 'ArrowDown') {
        e.preventDefault();
        if (!open) toggle();
      }
    }}
  >
    <Icon name="filter" size={16} />
    {#if hidden.length > 0}<span class="dot" aria-hidden="true"></span>{/if}
  </button>
  {#if open}
    <div class="backdrop" role="presentation" onclick={() => close(false)}></div>
    <ul
      bind:this={list}
      id="types-list"
      class="list"
      role="menu"
      tabindex="-1"
      aria-label={t('types.title')}
      aria-activedescendant={`types-opt-${active}`}
      onkeydown={onKey}
      transition:mFade
    >
      {#each FILE_TYPES as def, i (def.id)}
        <!-- svelte-ignore a11y_click_events_have_key_events (the menu handles keys) -->
        <li
          id={`types-opt-${i}`}
          role={CHECK}
          aria-checked={!hidden.includes(def.id)}
          class={{ active: i === active }}
          onclick={() => choose(i)}
          onpointermove={() => (active = i)}
        >
          <span class="box">{#if !hidden.includes(def.id)}<Icon name="check" size={12} />{/if}</span>
          <Icon name={def.icon} size={16} />
          {t(`types.${def.id}`)}
        </li>
      {/each}
      {#if hidden.length > 0}
        <li class="line" role="separator"></li>
        <!-- svelte-ignore a11y_click_events_have_key_events (the menu handles keys) -->
        <li
          id={`types-opt-${FILE_TYPES.length}`}
          role={ITEM}
          class={['all', { active: active === FILE_TYPES.length }]}
          onclick={() => choose(FILE_TYPES.length)}
          onpointermove={() => (active = FILE_TYPES.length)}
        >
          {t('types.showAll')}
        </li>
      {/if}
    </ul>
  {/if}
</div>

<style>
  .types {
    position: relative;
  }
  .trigger {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius-s);
    background: none;
    color: var(--text-2);
    cursor: pointer;
  }
  .trigger:hover,
  .trigger[aria-expanded='true'],
  .trigger.on {
    color: var(--text);
    border-color: var(--text-3);
  }
  .dot {
    position: absolute;
    top: 4px;
    right: 4px;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 0 2px var(--bg);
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
    min-width: 170px;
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
    gap: 8px;
    padding: 7px 10px 7px 6px;
    border-radius: var(--radius-s);
    font-size: 13px;
    white-space: nowrap;
    cursor: pointer;
  }
  .list li.active {
    background: var(--surface-3);
  }
  .box {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 14px;
    height: 14px;
    border: 1px solid var(--text-3);
    border-radius: 3px;
    color: var(--accent);
  }
  .list .line {
    height: 1px;
    margin: 4px 6px;
    padding: 0;
    border-radius: 0;
    background: var(--border);
    cursor: default;
  }
  .all {
    color: var(--accent);
    padding-left: 10px;
  }
</style>
