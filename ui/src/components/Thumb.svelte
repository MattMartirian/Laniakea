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
    background: color-mix(in srgb, var(--kind-image) 22%, var(--surface-2));
    color: var(--kind-image-text);
  }
  .video {
    background: color-mix(in srgb, var(--kind-video) 20%, var(--surface-2));
    color: var(--kind-video-text);
  }
  .audio {
    background: color-mix(in srgb, var(--kind-audio) 20%, var(--surface-2));
    color: var(--kind-audio-text);
  }
  .link {
    background: color-mix(in srgb, var(--kind-link) 20%, var(--surface-2));
    color: var(--kind-link-text);
  }
  .note,
  .pdf {
    background: color-mix(in srgb, var(--kind-note) 20%, var(--surface-2));
    color: var(--kind-note-text);
  }
  .folder {
    background: color-mix(in srgb, var(--accent) 16%, var(--surface-2));
    color: var(--accent);
  }
</style>
