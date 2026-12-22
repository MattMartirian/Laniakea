<script lang="ts">
  import type { Snippet } from 'svelte';

  /**
   * Shows and hides its content by easing its height and opacity. The content stays mounted and only
   * the CSS values move, so a toggle in the middle of the animation turns around from wherever it is
   * (nothing is removed and re-added, so nothing can snap). With motion off the transition has no time.
   */
  let { open, children }: { open: boolean; children: Snippet } = $props();
</script>

<div class={['reveal', open && 'open']} inert={!open}>
  <div class="inner">{@render children()}</div>
</div>

<style>
  .reveal {
    display: grid;
    grid-template-rows: 0fr;
    opacity: 0;
    transition:
      grid-template-rows var(--m-view) cubic-bezier(0.3, 0.8, 0.3, 1),
      opacity var(--m-view) ease-out;
  }
  .reveal.open {
    grid-template-rows: 1fr;
    opacity: 1;
  }
  .inner {
    min-height: 0;
    overflow: hidden;
    /* Room for focus rings, taken back with the same negative margin. */
    padding: 10px 3px 3px;
    margin: -3px -3px -3px;
  }
</style>
