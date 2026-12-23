<script lang="ts">
  /**
   * The screen of a song: a panel with its picture or a note, and the player itself. There is no picture to
   * zoom or turn; the bar below drives it exactly as it drives a video, through `video` (here an audio element).
   */
  import Icon from './Icon.svelte';
  import { api } from '../lib/api';
  import type { Item } from '../lib/api/types';
  import type { Playable } from '../lib/playable';

  let {
    item,
    video = $bindable(),
    failed = $bindable(false),
    ontap,
  }: {
    item: Item;
    /** The player, for the bar and the keys. */
    video?: Playable;
    /** The file could not be played (its format or codec is not supported). */
    failed?: boolean;
    /** A quick press on the panel. */
    ontap?: () => void;
  } = $props();

  const src = $derived(api.fileUrl(item) ?? undefined);

  function learnLength(player: HTMLAudioElement): void {
    const ms = Math.round(player.duration * 1000);
    if (!Number.isFinite(ms) || ms <= 0 || item.duration === ms) return;
    void api.setAudioMeta(item.id, ms).catch(() => undefined);
  }
</script>

<div class="audio">
  <button class="panel" type="button" tabindex="-1" aria-label={item.title} onclick={ontap}>
    <span class="note"><Icon name="audio" size={96} /></span>
  </button>
  <!-- No native controls: the bar below the stage drives it. Subtitles do not apply to music. -->
  <audio
    bind:this={video}
    {src}
    preload="metadata"
    onloadedmetadata={(e) => learnLength(e.currentTarget)}
    onerror={() => (failed = true)}
  ></audio>
</div>

<style>
  .audio {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
  }
  .panel {
    display: flex;
    align-items: center;
    justify-content: center;
    width: min(100%, 760px);
    height: min(100%, 360px);
    padding: 0;
    border: 1px solid rgb(255 255 255 / 0.1);
    border-radius: var(--radius-l, 14px);
    color: color-mix(in oklch, var(--accent) 55%, white);
    background: color-mix(in oklch, var(--accent) 14%, #0c0e16);
    cursor: default;
  }
  .note {
    display: grid;
    place-items: center;
  }
</style>
