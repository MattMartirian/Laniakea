<script lang="ts" module>
  /** Height of the text area under the preview; masonry layout depends on it. */
  export const CARD_FOOTER = 72;
</script>

<script lang="ts">
  /** Card for the masonry and cards views. The parent sets its size. */
  import Icon from './Icon.svelte';
  import Preview from './Preview.svelte';
  import type { Item } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { formatDate } from '../lib/format';

  let {
    item,
    index,
    active,
    selected,
    onToggle,
    onMenu,
  }: {
    item: Item | undefined;
    index: number;
    active: boolean;
    selected: boolean;
    onToggle: (event: MouseEvent) => void;
    onMenu: (button: HTMLElement) => void;
  } = $props();
</script>

<div
  id={`row-${index}`}
  class={['card', { active, selected }]}
  role="option"
  aria-selected={item ? selected : undefined}
  aria-label={item ? item.title : t('list.loading')}
>
  <div class="media">
    {#if item}
      <Preview id={item.id} kind={item.kind} iconSize={28} />
      <!-- Mouse affordances; keyboard selection uses Space and Shift+F10. -->
      <input
        class="check"
        type="checkbox"
        tabindex="-1"
        aria-hidden="true"
        checked={selected}
        onclick={(e) => {
          e.stopPropagation();
          onToggle(e);
        }}
      />
      <button
        type="button"
        class="menu"
        tabindex="-1"
        aria-hidden="true"
        onclick={(e) => {
          e.stopPropagation();
          onMenu(e.currentTarget);
        }}
      >
        <Icon name="more" size={16} />
      </button>
    {:else}
      <span class="skeleton"></span>
    {/if}
  </div>
  <div class="footer" style:height={`${CARD_FOOTER}px`}>
    {#if item}
      <span class="title">{item.title}</span>
      <span class="meta">
        <Icon name={item.kind} size={12} />
        {item.source ?? formatDate(item.modified)}
      </span>
    {/if}
  </div>
</div>

<style>
  .card {
    display: flex;
    flex-direction: column;
    height: 100%;
    overflow: hidden;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    transition:
      border-color var(--m-micro) ease-out,
      transform var(--m-micro) ease-out;
  }
  .card:hover {
    border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
  }
  :global([data-motion='full']) .card:hover {
    transform: translateY(-1px);
  }
  .card.selected {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .card.active {
    outline: 2px solid var(--focus);
    outline-offset: 1px;
  }
  .media {
    position: relative;
    flex: 1;
    min-height: 0;
  }
  .skeleton {
    display: block;
    width: 100%;
    height: 100%;
    background: var(--surface-3);
  }
  .check,
  .menu {
    position: absolute;
    top: 8px;
    opacity: 0;
    transition: opacity var(--m-micro) ease-out;
  }
  .check {
    left: 8px;
    width: 18px;
    height: 18px;
    accent-color: var(--accent);
  }
  .menu {
    right: 8px;
    display: inline-flex;
    padding: 4px;
    border: 0;
    border-radius: var(--radius-s);
    background: rgb(0 0 0 / 0.55);
    color: #fff;
  }
  .card:hover .check,
  .card:hover .menu,
  .card.selected .check,
  .card.active .menu {
    opacity: 1;
  }
  .footer {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: none;
    padding: 8px 12px;
  }
  .title {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    font-weight: 600;
    line-height: 1.3;
  }
  .meta {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin-top: auto;
    font-size: 12px;
    color: var(--text-3);
  }
</style>
