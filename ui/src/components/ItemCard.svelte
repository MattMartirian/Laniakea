<script lang="ts">
  /**
   * Card for the masonry and cards views. The parent sets its size; the
   * footer height must match the look the parent used for its layout.
   */
  import Icon from './Icon.svelte';
  import type { CardVariant } from './views/look';
  import Preview from './Preview.svelte';
  import type { Item } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { formatDate } from '../lib/format';
  import { settings } from '../lib/state/settings.svelte';

  let {
    item,
    index,
    active,
    selected,
    onToggle,
    onMenu,
    variant = 'standard',
    footer = 72,
  }: {
    item: Item | undefined;
    index: number;
    active: boolean;
    selected: boolean;
    onToggle: (event: MouseEvent) => void;
    onMenu: (button: HTMLElement) => void;
    variant?: CardVariant;
    footer?: number;
  } = $props();

  const showZone = $derived(item !== null && item !== undefined && item.zone !== 'public' && settings.showZoneBadge);
</script>

<div
  id={`row-${index}`}
  class={['card', variant, { active, selected }]}
  role="option"
  aria-selected={item ? selected : undefined}
  aria-label={item ? (showZone ? `${item.title}, ${t(`zone.${item.zone}`)}` : item.title) : t('list.loading')}
>
  <div class="media">
    {#if item}
      <Preview {item} iconSize={28} />
      {#if showZone && variant === 'bare'}
        <span class="zone bare-zone" role="img" aria-label={t(`zone.${item.zone}`)} data-tip={t(`zone.${item.zone}`)}><Icon name="unlock" size={20} /></span>
      {/if}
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
  {#if variant === 'bare'}
    {#if item}
      <span class="overlay">{item.title}</span>
    {/if}
  {:else}
    <div class={['footer', { zoned: showZone }]} style:height={`${footer}px`}>
      {#if item}
        {#if showZone}
          <!-- Files are only listed while their zone is open, so the padlock is the open one. -->
          <span class="zone" role="img" aria-label={t(`zone.${item.zone}`)} data-tip={t(`zone.${item.zone}`)}><Icon name="unlock" size={22} /></span>
        {/if}
        <span class="title">{item.title}</span>
        {#if variant === 'standard'}
          <span class="meta">
            <Icon name={item.kind} size={12} />
            {item.source ?? formatDate(item.modified)}
          </span>
        {/if}
      {/if}
    </div>
  {/if}
</div>

<style>
  .card {
    /* Only the title is text; holding a click on the image must not highlight the card. */
    user-select: none;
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
  /*
   * A padlock says the file lives in a protected zone. It sits in the title strip, bottom right, clear of the
   * extension badge that takes the thumbnail's own corner. Cards with no strip put it in the top right.
   */
  .zone {
    position: absolute;
    right: 10px;
    bottom: 8px;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    color: var(--accent);
  }
  /* The zone's name appears at once on hover, without the browser's slow tooltip. */
  .zone::after {
    content: attr(data-tip);
    position: absolute;
    right: 0;
    bottom: calc(100% + 4px);
    padding: 2px 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius-s);
    font-size: 12px;
    font-weight: 500;
    white-space: nowrap;
    color: var(--text);
    background: var(--surface-3);
    opacity: 0;
    pointer-events: none;
    transition: opacity var(--m-micro) ease-out;
  }
  .zone:hover::after {
    opacity: 1;
  }
  .bare-zone {
    z-index: 2;
    top: 6px;
    right: 6px;
    bottom: auto;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--surface-1) 80%, transparent);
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
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: none;
    padding: 8px 12px;
  }
  /* Room at the right for the padlock. */
  .footer.zoned {
    padding-right: 42px;
  }
  .title {
    user-select: text;
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    font-weight: 600;
    line-height: 1.3;
  }
  /* Dense look: smaller title, flatter card. */
  .compact {
    border-radius: var(--radius-s);
  }
  .compact .footer {
    justify-content: center;
    padding: 6px 10px;
  }
  .compact .title {
    font-size: 13px;
    font-weight: 500;
  }
  /* Bare look: image only; the title appears over it on hover or focus. */
  .bare {
    position: relative;
    border: 0;
    border-radius: var(--radius-s);
  }
  .bare.selected {
    box-shadow: 0 0 0 3px var(--accent);
  }
  .overlay {
    position: absolute;
    inset: auto 0 0 0;
    padding: 24px 10px 8px;
    background: linear-gradient(transparent, rgb(0 0 0 / 0.7));
    color: #fff;
    font-size: 13px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    opacity: 0;
    transition: opacity var(--m-micro) ease-out;
  }
  .bare:hover .overlay,
  .bare.active .overlay,
  .bare.selected .overlay {
    opacity: 1;
  }
  /* Flush look: no frame, the preview sits on the page with a short caption. */
  .flush {
    border: 0;
    border-radius: var(--radius-s);
    background: var(--surface-1);
  }
  .flush:hover {
    background: var(--surface-2);
  }
  .flush .footer {
    justify-content: center;
    padding: 0 12px;
  }
  .flush .title {
    -webkit-line-clamp: 1;
    line-clamp: 1;
    font-size: 14px;
    font-weight: 500;
  }
  .flush.selected {
    box-shadow: 0 0 0 2px var(--accent);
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
