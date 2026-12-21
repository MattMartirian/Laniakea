<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon, { type IconName } from './Icon.svelte';

  let {
    icon,
    title,
    body,
    children,
  }: { icon: IconName; title: string; body?: string; children?: Snippet } = $props();
</script>

<div class="empty">
  <span class="icon"><Icon name={icon} size={32} /></span>
  <h2>{title}</h2>
  {#if body}<p>{body}</p>{/if}
  {@render children?.()}
</div>

<style>
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    max-width: 420px;
    /* The parent centers it, in both directions, whatever the room. */
    margin: auto;
    padding: 32px 16px;
    text-align: center;
    color: var(--text-2);
  }
  .icon {
    color: var(--text-3);
  }
  h2 {
    margin: 4px 0 0;
    font-size: 17px;
    color: var(--text);
  }
  p {
    margin: 0 0 8px;
  }
</style>
