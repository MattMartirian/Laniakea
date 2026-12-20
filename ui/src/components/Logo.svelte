<script lang="ts">
  /** Laniakea mark: a core with flowing arms, drawn for this project. */
  let { size = 26 }: { size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 32 32" aria-hidden="true">
  <circle cx="16" cy="16" r="3" fill="var(--accent)" />
  <path
    d="M16 4c7 0 12 5 12 12M16 28C9 28 4 23 4 16M8 9c3-3 9-3 12 1M24 23c-3 3-9 3-12-1"
    fill="none"
    stroke="var(--accent)"
    stroke-width="2"
    stroke-linecap="round"
  />
</svg>
