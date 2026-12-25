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
  import { settings, type AudioView } from '../lib/state/settings.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { mExpand } from '../lib/motion/transitions';

  let {
    item,
    info,
    view,
    controls,
    video = $bindable(),
    failed = $bindable(false),
    ontap,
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
    /** A click on the empty space around or behind the controls: play or pause. */
    ontap?: () => void;
  } = $props();

  const src = $derived(api.fileUrl(item) ?? undefined);
  /** The cover, when the song has one: until the worker has answered there is none to show, so no empty box flashes. */
  const cover = $derived(info?.hasCover ? api.thumbUrl(item) : null);
  let coverFailed = $state(false);
  /** Width over height of the cover as it was drawn, so its box can fit it exactly. */
  let coverRatio = $state(1);
  const hasCover = $derived(!!cover && !coverFailed);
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

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions (Space does the same from the keyboard) -->
<div class="audio" onclick={(e) => e.target === e.currentTarget && ontap?.()}>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="panel" onclick={(e) => e.target === e.currentTarget && ontap?.()}>
    {#if cover && settings.audioCover && !coverFailed}
      <div class="cover" style:--ratio={coverRatio} transition:mExpand>
        <img
          src={cover}
          alt=""
          draggable="false"
          onload={(e) => {
            const img = e.currentTarget as HTMLImageElement;
            coverRatio = img.naturalWidth / Math.max(1, img.naturalHeight) || 1;
          }}
          onerror={() => (coverFailed = true)}
        />
      </div>
    {/if}
    {#if hasCover}
      <button
        class="cover-toggle"
        type="button"
        aria-pressed={settings.audioCover}
        title={t(settings.audioCover ? 'audio.cover.hide' : 'audio.cover.show')}
        aria-label={t(settings.audioCover ? 'audio.cover.hide' : 'audio.cover.show')}
        onclick={() => settings.setAudioCover(!settings.audioCover)}
      >
        <Icon name="image" size={16} />
      </button>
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
    position: relative;
    display: flex;
    align-items: stretch;
    gap: 20px;
    width: var(--player-w, min(100%, 880px));
    height: min(100%, 300px);
    container-type: size;
    padding: 20px;
    border: 1px solid rgb(255 255 255 / 0.1);
    border-radius: var(--radius-l, 14px);
    background: color-mix(in oklch, var(--accent) 12%, #0c0e16);
  }
  /* As tall as the panel allows, so it keeps the same margin above, below and on the left whatever its shape;
     one so wide that it would take more than 42% of the width gets shorter instead, and is centred. The box has
     the shape of the picture, so nothing is cropped, stretched or letterboxed. */
  .cover {
    flex: none;
    align-self: center;
    height: min(100cqh, calc(42cqw / var(--ratio, 1)));
    aspect-ratio: var(--ratio, 1);
    overflow: hidden;
    border-radius: var(--radius-m);
  }
  .cover img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .cover-toggle {
    position: absolute;
    top: 8px;
    right: 8px;
    z-index: 2;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-s);
    background: rgb(0 0 0 / 0.35);
    color: rgb(255 255 255 / 0.75);
    cursor: pointer;
  }
  .cover-toggle:hover {
    color: #fff;
    background: rgb(0 0 0 / 0.55);
  }
  .cover-toggle[aria-pressed='false'] {
    color: rgb(255 255 255 / 0.45);
  }
</style>
