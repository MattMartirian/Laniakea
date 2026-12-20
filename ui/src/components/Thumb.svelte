<script lang="ts">
  // Placeholder thumbnail: a tinted tile with the item type icon. Real
  // thumbnails will stream from the service and fade in through motion.
  import Icon from './Icon.svelte';
  import type { ItemKind } from '../lib/api/types';

  let { kind }: { kind: ItemKind | 'folder' } = $props();
</script>

<span class="thumb {kind}">
  <Icon name={kind} size={18} />
</span>

<style>
  .thumb {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
    width: 36px;
    height: 36px;
    border-radius: var(--radius-s);
    background: var(--surface-3);
    color: var(--text-2);
  }
  .image {
    background: color-mix(in srgb, #7c8cff 22%, var(--surface-2));
    color: #aeb8ff;
  }
  .video {
    background: color-mix(in srgb, #ff7c9c 20%, var(--surface-2));
    color: #ffadc1;
  }
  .audio {
    background: color-mix(in srgb, #4fd1b5 20%, var(--surface-2));
    color: #8fe6d3;
  }
  .link {
    background: color-mix(in srgb, #f2c46d 20%, var(--surface-2));
    color: #f5d590;
  }
  .note,
  .pdf {
    background: color-mix(in srgb, #b98cff 20%, var(--surface-2));
    color: #d2b6ff;
  }
  .folder {
    background: color-mix(in srgb, var(--accent) 16%, var(--surface-2));
    color: var(--accent);
  }
  :global([data-theme='light']) .thumb {
    color: var(--text);
  }
</style>
