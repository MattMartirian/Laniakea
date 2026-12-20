<script lang="ts">
  // Lock that opens and closes (P3 catalog). The shackle moves only when
  // movement is allowed; the icon shape itself always shows the state (V-06).
  let { open, size = 18 }: { open: boolean; size?: number } = $props();
</script>

<svg
  class={['lock', { open }]}
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.7"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  focusable="false"
>
  <path d="M6 11h12v9H6z" />
  <path class="shackle" d="M8.5 11V8a3.5 3.5 0 0 1 7 0v3" />
</svg>

<style>
  .shackle {
    transform-origin: 15.5px 11px;
    transition: transform var(--m-micro) ease-out;
  }
  .open .shackle {
    transform: translateY(-2px) rotate(25deg);
  }
</style>
