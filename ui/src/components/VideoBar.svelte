<script lang="ts">
  /**
   * Controls under a video: play and pause, the timeline, volume, speed, full screen and "use this frame as the
   * thumbnail". They are our own, not the browser's, so the video itself is free for the wheel (zoom) and the
   * drag. The bar only reads the player's state and calls its methods.
   */
  import Icon from './Icon.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { formatDuration } from '../lib/format';
  import { nextSpeed, toggleMute, togglePlay } from '../lib/player';

  let {
    video,
    onfullscreen,
    onframe,
  }: { video: HTMLVideoElement | undefined; onfullscreen: () => void; onframe: () => void } = $props();

  let time = $state(0);
  let length = $state(0);
  let paused = $state(true);
  let muted = $state(false);
  let volume = $state(1);
  let rate = $state(1);
  let scrubbing = false;

  $effect(() => {
    const v = video;
    if (!v) return;
    const sync = () => {
      if (!scrubbing) time = v.currentTime;
      length = Number.isFinite(v.duration) ? v.duration : 0;
      paused = v.paused;
      muted = v.muted;
      volume = v.volume;
      rate = v.playbackRate;
    };
    sync();
    const events = ['timeupdate', 'durationchange', 'loadedmetadata', 'play', 'pause', 'ended', 'volumechange', 'ratechange', 'seeked'];
    for (const e of events) v.addEventListener(e, sync);
    // `timeupdate` is slow (a few times a second); while playing the timeline follows the frames.
    let frame = 0;
    const follow = () => {
      sync();
      frame = requestAnimationFrame(follow);
    };
    const start = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(follow);
    };
    const stop = () => cancelAnimationFrame(frame);
    v.addEventListener('play', start);
    v.addEventListener('pause', stop);
    v.addEventListener('ended', stop);
    if (!v.paused) start();
    return () => {
      for (const e of events) v.removeEventListener(e, sync);
      v.removeEventListener('play', start);
      v.removeEventListener('pause', stop);
      v.removeEventListener('ended', stop);
      cancelAnimationFrame(frame);
    };
  });

  function seek(value: number): void {
    time = value;
    if (video) video.currentTime = value;
  }

  const shownVolume = $derived(muted ? 0 : volume);
</script>

<div class="bar" role="group" aria-label={t('viewer.timeline')}>
  <button class="btn icon ghost" type="button" aria-label={t(paused ? 'viewer.play' : 'viewer.pause')} onclick={() => togglePlay(video)}>
    <Icon name={paused ? 'play' : 'pause'} />
  </button>
  <span class="time">{formatDuration(time * 1000)}</span>
  <input
    class="line"
    type="range"
    min="0"
    max={length || 1}
    step="0.01"
    value={time}
    aria-label={t('viewer.timeline')}
    style:--done={`${length ? (time / length) * 100 : 0}%`}
    onpointerdown={() => (scrubbing = true)}
    onpointerup={() => (scrubbing = false)}
    onpointercancel={() => (scrubbing = false)}
    oninput={(e) => seek(Number(e.currentTarget.value))}
  />
  <span class="time">{formatDuration(length * 1000)}</span>
  <button class="btn icon ghost" type="button" aria-label={t(muted ? 'viewer.unmute' : 'viewer.mute')} onclick={() => toggleMute(video)}>
    <Icon name={muted || volume === 0 ? 'mute' : 'volume'} />
  </button>
  <input
    class="volume"
    type="range"
    min="0"
    max="1"
    step="0.02"
    value={shownVolume}
    aria-label={t('viewer.volume')}
    style:--done={`${shownVolume * 100}%`}
    oninput={(e) => {
      if (!video) return;
      video.volume = Number(e.currentTarget.value);
      video.muted = video.volume === 0;
    }}
  />
  <button class="btn ghost speed" type="button" aria-label={t('viewer.speed', { rate })} title={t('viewer.speed', { rate })} onclick={() => video && (video.playbackRate = nextSpeed(rate))}>
    {rate}x
  </button>
  <button class="btn icon ghost" type="button" aria-label={t('viewer.frameThumb')} title={t('viewer.frameThumb')} onclick={onframe}>
    <Icon name="camera" />
  </button>
  <button class="btn icon ghost" type="button" aria-label={t('viewer.fullscreen')} title={t('viewer.fullscreen')} onclick={onfullscreen}>
    <Icon name="expand" />
  </button>
</div>

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: 6px;
    width: min(100%, 880px);
    margin: 0 auto;
    padding: 6px 10px;
    border-radius: var(--radius-m);
    background: rgb(255 255 255 / 0.06);
  }
  .time {
    min-width: 40px;
    font-size: 12.5px;
    font-variant-numeric: tabular-nums;
    text-align: center;
    color: rgb(255 255 255 / 0.75);
  }
  .speed {
    min-width: 44px;
    padding-inline: 6px;
    font-size: 12.5px;
    font-variant-numeric: tabular-nums;
  }
  input[type='range'] {
    appearance: none;
    height: 18px;
    margin: 0;
    background: transparent;
    cursor: pointer;
  }
  .line {
    flex: 1;
    min-width: 80px;
  }
  .volume {
    width: 72px;
  }
  input[type='range']::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 2px;
    background: linear-gradient(to right, var(--accent) var(--done), rgb(255 255 255 / 0.22) var(--done));
  }
  input[type='range']::-webkit-slider-thumb {
    appearance: none;
    width: 12px;
    height: 12px;
    margin-top: -4px;
    border-radius: 50%;
    border: 0;
    background: #fff;
    transition: transform var(--m-micro) ease-out;
  }
  input[type='range']:hover::-webkit-slider-thumb {
    transform: scale(1.2);
  }
  input[type='range']:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
</style>
