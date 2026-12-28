<script lang="ts">
  /**
   * Card for the masonry and cards views. The parent sets its size; the
   * footer height must match the look the parent used for its layout.
   */
  import Icon from './Icon.svelte';
  import Preview from './Preview.svelte';
  import type { Item } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { itemLabel, protectionBadge } from '../lib/library-actions';
  import { library } from '../lib/state/library.svelte';
  import { settings } from '../lib/state/settings.svelte';
  import { tip } from '../lib/tooltip';

  let {
    item,
    index,
    active,
    selected,
    onToggle,
    onMenu,
    footer,
  }: {
    item: Item | undefined;
    index: number;
    active: boolean;
    selected: boolean;
    onToggle: (event: MouseEvent) => void;
    onMenu: (button: HTMLElement) => void;
    footer: number;
  } = $props();

  /** The padlock marks a file from a protected zone seen outside it; inside the zone's own folders it says nothing new. */
  const badge = $derived(item ? protectionBadge(item) : null);
  const label = $derived(item ? itemLabel(item) : '');
</script>

<div
  id={`row-${index}`}
  class={['card', { active, selected }]}
  role="option"
  aria-selected={item ? selected : undefined}
  aria-label={item ? (badge && badge !== label ? `${label}, ${badge}` : label) : t('list.loading')}
>
  <div class="media">
    {#if item}
      <Preview {item} iconSize={28} />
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
  <div class={['footer', { zoned: badge }]} style:height={`${footer}px`}>
    {#if item}
      {#if badge}
        <!-- Files are only listed while their zone is open, so the padlock is the open one, but for a file with its own. -->
        <span class="zone" role="img" aria-label={badge} {@attach tip(badge)}><Icon name={item.locked ? 'lock' : 'unlock'} size={22} /></span>
      {/if}
      <span class="title">{label}</span>
    {/if}
  </div>
</div>

<style>
  .card {
    /* Only the title is text; holding a click on the image must not highlight the card. */
    user-select: none;
    display: flex;
    flex-direction: column;
    height: 100%;
    overflow: hidden;
    /* No frame: the preview sits on the page with a short caption. */
    background: var(--surface-1);
    border-radius: var(--radius-s);
    transition: transform var(--m-micro) ease-out;
  }
  .card:hover {
    background: var(--surface-2);
  }
  :global([data-motion='full']) .card:hover {
    transform: translateY(-1px);
  }
  .card.selected {
    box-shadow: 0 0 0 2px var(--accent);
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
   * extension badge that takes the thumbnail's own corner.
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
  .skeleton {
    display: block;
    width: 100%;
    height: 100%;
    background: var(--surface-3);
  }
  .check,
  .menu {
    position: absolute;
    /* Above everything the preview draws (the GIF badge and its click layer), so a small card still hits them. */
    z-index: 3;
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
    justify-content: center;
    gap: 2px;
    flex: none;
    padding: 0 12px;
  }
  /* Room at the right for the padlock. */
  .footer.zoned {
    padding-right: 42px;
  }
  .title {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 1;
    line-clamp: 1;
    font-size: 14px;
    font-weight: 500;
    line-height: 1.3;
  }
</style>
