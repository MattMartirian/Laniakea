<script lang="ts">
  /**
   * The screen of a song: a panel with its cover (when it has one) and the song drawn as the user chose, and
   * the player itself. There is no picture to zoom or turn; the bar below drives it exactly as it drives a
   * video, through `video` (here an audio element).
   */
  import AudioVisual from './AudioVisual.svelte';
  import Icon from './Icon.svelte';
  import { api } from '../lib/api';
  import type { AudioInfo, Item } from '../lib/api/types';
  import type { Playable } from '../lib/playable';
  import type { VideoControls } from '../lib/video-controls.svelte';
  import type { AudioView } from '../lib/state/settings.svelte';

  let {
    item,
    info,
    view,
    controls,
    video = $bindable(),
    failed = $bindable(false),
  }: {
    item: Item;
    /** What the worker read from the song; null until it has, or when it could not. */
    info: AudioInfo | null;
    view: AudioView;
    controls: VideoControls;
    /** The player, for the bar and the keys. */
    video?: Playable;
    /** The file could not be played (its format or codec is not supported). */
    failed?: boolean;
  } = $props();

  const src = $derived(api.fileUrl(item) ?? undefined);
  const cover = $derived(info?.hasCover ? api.thumbUrl(item) : null);
  let coverFailed = $state(false);
  $effect(() => {
    void item.id;
    coverFailed = false;
  });

  function learnLength(player: HTMLAudioElement): void {
    const ms = Math.round(player.duration * 1000);
    if (!Number.isFinite(ms) || ms <= 0 || item.duration === ms) return;
    void api.setAudioMeta(item.id, ms).catch(() => undefined);
  }
</script>

<div class="audio">
  <div class="panel">
    {#if cover && !coverFailed}
      <img class="cover" src={cover} alt="" draggable="false" onerror={() => (coverFailed = true)} />
    {:else}
      <span class="note"><Icon name="audio" size={56} /></span>
    {/if}
    <AudioVisual
      {view}
      {info}
      seedKey={item.id}
      time={controls.time}
      length={controls.length}
      player={video instanceof HTMLAudioElement ? video : undefined}
      playing={!controls.paused}
      onseek={(s) => controls.seek(s)}
      onscrub={(on) => controls.scrub(on)}
    />
  </div>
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
    align-items: stretch;
    gap: 20px;
    width: min(100%, 820px);
    height: min(100%, 300px);
    padding: 20px;
    border: 1px solid rgb(255 255 255 / 0.1);
    border-radius: var(--radius-l, 14px);
    background: color-mix(in oklch, var(--accent) 12%, #0c0e16);
  }
  .cover,
  .note {
    flex: none;
    align-self: center;
    width: min(100%, 220px);
    max-width: 38%;
    aspect-ratio: 1;
    border-radius: var(--radius-m);
    object-fit: cover;
  }
  .note {
    display: grid;
    place-items: center;
    color: color-mix(in oklch, var(--accent) 60%, white);
    background: color-mix(in oklch, var(--accent) 18%, #0c0e16);
  }
</style>
