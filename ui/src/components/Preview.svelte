<script lang="ts">
  /**
   * Thumbnail of an item, filling its parent box. Shows a calm generated
   * placeholder (gradient from the id plus the type icon) until the real
   * thumbnail arrives from the service, which then fades in over it. What shows
   * it is the same thing that says it has loaded, so it can never be loaded
   * and hidden. Items without a thumbnail keep the placeholder.
   */
  import { untrack } from 'svelte';
  import Icon from './Icon.svelte';
  import { api } from '../lib/api';
  import type { Item } from '../lib/api/types';
  import { hashString } from '../lib/mock/random';
  import { formatDuration } from '../lib/format';
  import { requestFrame } from '../lib/video-frames';
  import { MAX_LIVE_BYTES, requestLive } from '../lib/gif-live';
  import { motion } from '../lib/motion/index.svelte';
  import { mFade } from '../lib/motion/transitions';
  import { settings } from '../lib/state/settings.svelte';
  import { holder, recentThumbs } from '../lib/thumb-cache';
  import { thumbQueue } from '../lib/thumb-queue';
  import { guardOf } from '../lib/zones';
  import { thumbLog, timing, who } from '../lib/state/thumblog.svelte';
  import { badgeFor } from '../lib/extensions';
  import { downsample, pseudoPeaks } from '../lib/audio-visual';

  let { item, iconSize = 22, still = false, badge = true }: { item: Item; iconSize?: number; still?: boolean; badge?: boolean } = $props();

  /** The file's extension, when Settings say to show it (not on the smallest thumbnails). */
  const extension = $derived(
    badge && iconSize >= 22 && !item.missing && !item.locked
      ? badgeFor(item.name, { all: settings.extensionsAll, rare: settings.extensionsRare, on: new Set(settings.extensionsOn) })
      : null,
  );

  const hue = $derived(hashString(item.id) % 360);
  const angle = $derived((hashString(item.id) >> 9) % 180);
  const src = $derived(api.thumbUrl(item));
  /** Tiny images (sprites, icons) enlarge with hard pixels instead of blur. */
  const tiny = $derived(item.width <= 128 && item.height <= 128);

  // What has loaded or failed is remembered by the address it was for, not as a flag to reset when the item changes:
  // a card that now shows another file (or the same one again, after a filter) can never keep the last file's state,
  // and a load that finishes before an effect could reset a flag is still counted.
  let loadedSrc = $state<string | undefined>();
  let failedSrc = $state<string | undefined>();
  // A thumbnail that fails to come is asked for again, up to three times, a little later (a busy service, a request
  // cut short when a card was reused): the retry is a new address, so the browser does not answer from the failure.
  let tries = $state<{ src: string | null; n: number }>({ src: null, n: 0 });
  const attempt = $derived(tries.src === src ? tries.n : 0);
  const shown = $derived(src != null && attempt > 0 ? `${src}${src.includes('?') ? '&' : '?'}r=${attempt}` : src);
  const loaded = $derived(shown != null && loadedSrc === shown);
  const failed = $derived(shown != null && failedSrc === shown && !loaded);
  const RETRIES = 3;

  // The address waits for its turn (see thumb-queue.ts). One that is granted stays on the card while a newer picture of
  // the same file waits, but never on a card that now shows another file.
  const id = $derived(item.id);
  let granted = $state.raw<{ id: string; src: string } | undefined>();
  const asked = $derived(granted?.id === id ? granted.src : undefined);
  let erroredSrc = $state<string | undefined>();
  // Once a picture of this file has been drawn it stays in sight, also while a newer one takes its place.
  let drawnId = $state<string | undefined>();
  const drawn = $derived(drawnId === id);
  /** Nothing of Hidden is kept in memory (see thumb-cache.ts). */
  const keeps = $derived(guardOf(item) !== 'hidden' && !item.locked);
  /** The age of that memory when the picture was asked for. */
  let askedAt = -1;
  // One seen lately is there from the first frame: no turn to wait for and no fade.
  untrack(() => {
    if (!shown || !keeps || !recentThumbs.has(shown)) return;
    granted = { id, src: shown };
    loadedSrc = shown;
    drawnId = id;
  });
  const pending = $derived(shown != null && !loaded && erroredSrc !== shown);
  $effect(() => {
    if (!pending || !shown || !root) return;
    const turn = { id, src: shown };
    // Given back when it has loaded or failed, and when the card goes away or shows another file.
    return thumbQueue.request(root, () => {
      askedAt = recentThumbs.age;
      granted = turn;
    });
  });

  /** The browser goes on loading a picture whose element is gone: without its address, the request is called off. */
  const callOff = (img: HTMLImageElement) => () => img.removeAttribute('src');

  /** Asks again for the thumbnail of this card's file under a new address; a video also gets its frame drawn again. */
  const retry = (wasFor: string | null) => {
    if (src !== wasFor || loaded) return;
    tries = { src: wasFor, n: attempt + 1 };
    thumbLog.add('retry', { card: who(item), n: attempt + 1 });
    if (item.kind === 'video') requestFrame(item);
  };

  const arrived = (img: HTMLImageElement) => {
    loadedSrc = img.getAttribute('src') ?? undefined;
    drawnId = id;
    if (keeps && loadedSrc) recentThumbs.keep(loadedSrc, askedAt, () => holder(img.src));
  };

  /** An image that is already complete (from the cache) may never fire `load` for the address it was given. */
  const settled = (img: HTMLImageElement) => {
    if (asked === shown && img.complete && img.naturalWidth > 0 && img.getAttribute('src') === shown) arrived(img);
  };

  /** A song without a cover gets a made-up waveform behind its note: the same for the same file. */
  const isSong = $derived(item.kind === 'audio' && !item.missing);
  const waveBars = $derived(isSong ? downsample(pseudoPeaks(item.id, 256), 21) : []);
  const showWave = $derived(isSong && (!src || failed) && iconSize >= 22);

  // A GIF in view moves, a few at a time (see gif-live.ts), unless motion is reduced or it is too big to bother.
  const isGif = $derived(item.kind === 'image' && !item.missing && /\.gif$/i.test(item.name));
  const canMove = $derived(isGif && !still && settings.gifThumbs && item.size <= MAX_LIVE_BYTES && motion.level === 'full');
  let root = $state<HTMLElement>();
  let visible = $state(false);
  let moving = $state(false);
  const liveSrc = $derived(moving ? api.fileUrl(item) : null);
  // The still thumbnail is hidden only once the moving GIF over it has really been drawn (a transparent GIF would
  // show both), and only for that address: a card handed another file, or a GIF that fails, shows its still again.
  let paintedSrc = $state<string | undefined>();
  const livePainted = $derived(liveSrc != null && paintedSrc === liveSrc);

  $effect(() => {
    if (!canMove || !root) return;
    const watch = new IntersectionObserver(([entry]) => (visible = entry.isIntersecting), { rootMargin: '50px' });
    watch.observe(root);
    return () => {
      watch.disconnect();
      visible = false;
    };
  });

  $effect(() => {
    if (!canMove || !visible) return;
    const give = requestLive(item.id, () => (moving = true));
    return () => {
      give();
      moving = false;
    };
  });

</script>

<span
  bind:this={root}
  class={['preview', { missing: item.missing }]}
  style:--hue={hue}
  style:--angle={`${angle}deg`}
>
  {#if !loaded && ((item.kind !== 'video' && !isSong) || item.missing || failed)}
    <span class="icon" out:mFade><Icon name={item.missing ? 'close' : item.locked ? 'lock' : item.kind} size={iconSize} /></span>
  {/if}
  <!-- Not there until it has an address: the browser draws an outline around a picture without one. -->
  {#if asked && !failed}
    <img
      class={{ tiny, drawn, covered: livePainted }}
      src={asked}
      alt=""
      draggable="false"
      {@attach settled}
      {@attach callOff}
      onload={(e) => {
        arrived(e.currentTarget as HTMLImageElement);
        thumbLog.add('load', { card: who(item), attempt, width: (e.currentTarget as HTMLImageElement).naturalWidth, request: timing(shown) });
      }}
      onerror={(e) => {
        const wasFor = src;
        erroredSrc = e.currentTarget.getAttribute('src') ?? undefined;
        thumbLog.add('error', { card: who(item), attempt, request: timing(shown) });
        if ((item.kind === 'image' || item.kind === 'video') && attempt < RETRIES && !loaded) {
          setTimeout(() => retry(wasFor), 500 * (attempt + 1));
          return;
        }
        failedSrc = e.currentTarget.getAttribute('src') ?? undefined;
        // A song without a cover has no thumbnail at all.
      }}
    />
  {/if}
  {#if liveSrc}
    <!-- The GIF itself, over its still thumbnail, once it has loaded: the browser animates it. -->
    <img
      class={['live', { tiny }]}
      src={liveSrc}
      alt=""
      draggable="false"
      {@attach callOff}
      onload={(e) => {
        const live = e.currentTarget as HTMLImageElement;
        const address = live.getAttribute('src') ?? undefined;
        // Drawn means decoded: until then the still stays.
        void live.decode().then(
          () => (paintedSrc = address),
          () => undefined,
        );
      }}
    />
  {/if}
  {#if showWave}
    <span class="wave" aria-hidden="true">
      {#each waveBars as bar, i (i)}<i style:height={`${14 + (bar / 255) * 70}%`}></i>{/each}
    </span>
  {/if}
  {#if isSong}
    <span class="play" style:--size={`${Math.max(22, iconSize * 1.6)}px`} aria-hidden="true"><Icon name="audio" size={Math.max(12, iconSize * 0.8)} /></span>
    {#if item.duration}<span class="length">{formatDuration(item.duration)}</span>{/if}
  {/if}
  {#if item.kind === 'video' && !item.missing}
    <span class="play" style:--size={`${Math.max(22, iconSize * 1.6)}px`} aria-hidden="true"><Icon name="play" size={Math.max(12, iconSize * 0.8)} /></span>
    {#if item.duration}<span class="length">{formatDuration(item.duration)}</span>{/if}
  {/if}
  {#if extension}<span class="ext">.{extension}</span>{/if}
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
    /*
     * Each card gets a tint from its own hue, mixed into the theme's surface and text colours, so it follows the
     * theme fade with everything else and needs no light or dark rule of its own.
     */
    color: color-mix(in oklch, hsl(var(--hue) 60% 60%) 45%, var(--text-2));
    background: linear-gradient(
      var(--angle),
      color-mix(in oklch, hsl(var(--hue) 55% 50%) 24%, var(--surface-3)),
      color-mix(in oklch, hsl(calc(var(--hue) + 40) 55% 50%) 18%, var(--surface-2))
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
  img.drawn {
    opacity: 1;
  }
  .icon {
    display: flex;
  }
  img.covered {
    visibility: hidden;
  }
  img.live {
    opacity: 1;
    z-index: 1;
  }
  img.tiny {
    image-rendering: pixelated;
  }
  /* Marks a video: a play button over the frame and its length in a corner. */
  .play {
    z-index: 2;
    position: absolute;
    top: 50%;
    left: 50%;
    display: flex;
    align-items: center;
    justify-content: center;
    width: var(--size);
    height: var(--size);
    padding-left: 2px;
    transform: translate(-50%, -50%);
    border-radius: 50%;
    color: #fff;
    background: rgb(0 0 0 / 0.45);
    backdrop-filter: blur(2px);
    pointer-events: none;
  }
  /* The made-up waveform of a song with no cover: thin bars, centred, in the card's own tint. */
  .wave {
    position: absolute;
    inset: 18% 10%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 3%;
    opacity: 0.4;
    pointer-events: none;
  }
  .wave i {
    flex: 1;
    max-width: 6px;
    border-radius: 3px;
    background: currentColor;
  }
  /* The file's extension, bottom right. */
  .ext {
    z-index: 2;
    position: absolute;
    right: 6px;
    bottom: 6px;
    padding: 1px 6px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 600;
    color: #fff;
    background: rgb(0 0 0 / 0.55);
    pointer-events: none;
  }
  /* A video's length sits bottom left; the extension takes the bottom right. */
  .length {
    z-index: 2;
    position: absolute;
    bottom: 6px;
    left: 6px;
    padding: 1px 6px;
    border-radius: 999px;
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: #fff;
    background: rgb(0 0 0 / 0.55);
    pointer-events: none;
  }
</style>
