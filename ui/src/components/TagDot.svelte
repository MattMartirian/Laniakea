<script lang="ts">
  /** The colour of a tag as a small dot. It shows nothing when the tag has no colour. */
  import { tags } from '../lib/state/tags.svelte';

  let { name, color }: { name?: string; color?: string | null } = $props();

  const shown = $derived(color !== undefined ? color : name ? tags.colorOf(name) : null);
</script>

{#if shown}
  <span class="dot" style:background={shown} aria-hidden="true"></span>
{/if}

<style>
  .dot {
    display: inline-block;
    flex: none;
    width: 9px;
    height: 9px;
    border-radius: 50%;
    box-shadow: 0 0 0 1px rgb(255 255 255 / 0.25);
  }
</style>
