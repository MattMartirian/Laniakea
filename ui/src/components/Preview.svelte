<script lang="ts">
  /**
   * Generated stand-in for a thumbnail: a calm two-tone gradient picked from
   * the item id, plus the type icon. Real thumbnails will replace it and fade
   * in through the motion module. Fills its parent box.
   */
  import Icon from './Icon.svelte';
  import type { ItemKind } from '../lib/api/types';
  import { hashString } from '../lib/mock/random';

  let { id, kind, iconSize = 22 }: { id: string; kind: ItemKind; iconSize?: number } = $props();

  const hue = $derived(hashString(id) % 360);
  const angle = $derived((hashString(id) >> 9) % 180);
</script>

<span class="preview" style:--hue={hue} style:--angle={`${angle}deg`}>
  <Icon name={kind} size={iconSize} />
</span>

<style>
  .preview {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
    color: hsl(var(--hue) 30% 82% / 0.75);
    background: linear-gradient(
      var(--angle),
      hsl(var(--hue) 22% 34%),
      hsl(calc(var(--hue) + 40) 26% 24%)
    );
  }
  :global([data-theme='light']) .preview {
    color: hsl(var(--hue) 30% 30% / 0.7);
    background: linear-gradient(
      var(--angle),
      hsl(var(--hue) 30% 84%),
      hsl(calc(var(--hue) + 40) 28% 74%)
    );
  }
</style>
