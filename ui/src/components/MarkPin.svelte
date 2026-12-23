<script lang="ts">
  /** A numbered pin: the same drawing on the timeline and in the list of marks, so each is known by its number. */
  let { n, size = 18 }: { n: number; size?: number } = $props();
</script>

<svg
  class="pin"
  width={size * 0.8}
  height={size}
  viewBox="0 0 16 20"
  aria-hidden="true"
  focusable="false"
>
  <path d="M8 19.5C8 19.5 1 13.2 1 7.6a7 7 0 0 1 14 0c0 5.6-7 11.9-7 11.9z" />
  <text x="8" y="10.6" text-anchor="middle">{n}</text>
</svg>

<style>
  .pin {
    display: block;
    overflow: visible;
  }
  .pin path {
    fill: var(--accent);
    stroke: rgb(0 0 0 / 0.35);
    stroke-width: 0.8;
  }
  .pin text {
    font-size: 8.5px;
    font-weight: 700;
    font-family: inherit;
    fill: var(--accent-text);
  }
</style>
