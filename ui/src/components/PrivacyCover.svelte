<script lang="ts">
  /**
   * What the window shows instead of the library while another one is in use (`cover`). It appears at once and leaves
   * with a fade. The rest is made transparent, not only put behind: a dialog is drawn over everything, and one can open
   * meanwhile. It keeps its focus, so whoever comes back goes on typing where they were.
   */
  import Icon from './Icon.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { mFade } from '../lib/motion/transitions';
  import { cover } from '../lib/state/cover.svelte';

  $effect(() => {
    document.documentElement.toggleAttribute('data-covered', cover.on);
    return () => document.documentElement.removeAttribute('data-covered');
  });
</script>

<svelte:window onblur={() => cover.leave()} onfocus={() => cover.back()} onpointerdowncapture={() => cover.back()} />

{#if cover.on}
  <div class="privacy-cover" out:mFade>
    <Icon name="lock" size={32} />
    <p>{t('cover.title')}</p>
  </div>
{/if}

<style>
  .privacy-cover {
    position: fixed;
    inset: 0;
    z-index: 1000;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 12px;
    color: var(--text-2);
    background: var(--bg);
  }
  p {
    margin: 0;
  }
  :global(:root[data-covered] :is(#app > :not(.privacy-cover), body > :not(#app), dialog, [popover])) {
    opacity: 0 !important;
    transition: none !important;
  }
  :global(:root[data-covered] dialog::backdrop) {
    opacity: 0 !important;
  }
</style>
