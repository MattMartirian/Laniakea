<script lang="ts">
  /**
   * Thumbnail of an item, filling its parent box. Shows a calm generated
   * placeholder (gradient from the id plus the type icon) until the real
   * thumbnail arrives from the service, then fades it in through the motion
   * module. Items without a thumbnail keep the placeholder.
   */
  import Icon from './Icon.svelte';
  import { api } from '../lib/api';
  import type { Item } from '../lib/api/types';
  import { hashString } from '../lib/mock/random';

  let { item, iconSize = 22 }: { item: Item; iconSize?: number } = $props();

  const hue = $derived(hashString(item.id) % 360);
  const angle = $derived((hashString(item.id) >> 9) % 180);
  const src = $derived(api.thumbUrl(item));
  /** Tiny images (sprites, icons) enlarge with hard pixels instead of blur. */
  const tiny = $derived(item.width <= 128 && item.height <= 128);

  let loaded = $state(false);
  let failed = $state(false);

  // A new item in the same box starts over.
  $effect(() => {
    void src;
    loaded = false;
    failed = false;
  });
</script>

<span
  class={['preview', { missing: item.missing }]}
  style:--hue={hue}
  style:--angle={`${angle}deg`}
>
  {#if !loaded}
    <Icon name={item.missing ? 'close' : item.kind} size={iconSize} />
  {/if}
  {#if src && !failed}
    <img
      class={{ loaded, tiny }}
      {src}
      alt=""
      loading="lazy"
      decoding="async"
      draggable="false"
      onload={() => (loaded = true)}
      onerror={() => (failed = true)}
    />
  {/if}
</span>

<style>
  .preview {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
    overflow: hidden;
    color: hsl(var(--hue) 30% 82% / 0.75);
    background: linear-gradient(
      var(--angle),
      hsl(var(--hue) 22% 34%),
      hsl(calc(var(--hue) + 40) 26% 24%)
    );
  }
  :global([data-scheme='light']) .preview {
    color: hsl(var(--hue) 30% 30% / 0.7);
    background: linear-gradient(
      var(--angle),
      hsl(var(--hue) 30% 84%),
      hsl(calc(var(--hue) + 40) 28% 74%)
    );
  }
  /* Missing file (GDD 5.5): red tint plus an icon, never color alone (V-06). */
  .preview.missing {
    color: var(--danger);
    background: color-mix(in srgb, var(--danger) 18%, var(--surface-2));
  }
  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0;
    transition: opacity var(--m-micro) ease-out;
  }
  img.loaded {
    opacity: 1;
  }
  img.tiny {
    image-rendering: pixelated;
  }
</style>
