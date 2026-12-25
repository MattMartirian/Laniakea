<script lang="ts">
  /**
   * Thumbnail of an item, filling its parent box. Shows a calm generated
   * placeholder (gradient from the id plus the type icon) until the real
   * thumbnail arrives from the service. The picture is always drawn over the
   * placeholder, with no state or fade between a loaded file and its being
   * visible, so it can never be loaded and hidden. Items without a thumbnail
   * keep the placeholder.
   */
  import Icon from './Icon.svelte';
  import { api } from '../lib/api';
  import type { Item } from '../lib/api/types';
  import { hashString } from '../lib/mock/random';
  import { formatDuration } from '../lib/format';
  import { requestFrame } from '../lib/video-frames';
  import { MAX_LIVE_BYTES, requestLive } from '../lib/gif-live';
  import { motion } from '../lib/motion/index.svelte';
  import { settings } from '../lib/state/settings.svelte';
  import { thumbLog, timing, who } from '../lib/state/thumblog.svelte';
  import { badgeFor } from '../lib/extensions';
  import { downsample, pseudoPeaks } from '../lib/audio-visual';

  let { item, iconSize = 22, still = false, badge = true }: { item: Item; iconSize?: number; still?: boolean; badge?: boolean } = $props();

  /** The file's extension, when Settings say to show it (not on the smallest thumbnails). */
  const extension = $derived(
    badge && iconSize >= 22 && !item.missing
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
  let img = $state<HTMLImageElement>();
  /** The picture was shown by hand because the card's own fade never did (see the check below). */
  let revealed = false;
  const RETRIES = 3;
  const WATCH_MS = 1500;

  /** For the log: what could hide a loaded picture, the size it has and the first ancestor that is see-through or hidden. */
  const whyInvisible = (el: HTMLElement) => {
    const own = getComputedStyle(el);
    const box = el.getBoundingClientRect();
    let hidden = 'none';
    for (let up = el.parentElement; up && up !== document.body; up = up.parentElement) {
      const css = getComputedStyle(up);
      if (css.opacity !== '1' || css.visibility !== 'visible' || css.display === 'none') {
        hidden = `${up.tagName.toLowerCase()}.${String(up.className).split(' ')[0]}:opacity=${css.opacity},visibility=${css.visibility},display=${css.display}`;
        break;
      }
    }
    return { class: el.className, visibility: own.visibility, transition: own.transitionDuration, box: `${Math.round(box.width)}x${Math.round(box.height)}`, ancestor: hidden, motion: document.documentElement.dataset.motion ?? '' };
  };

  /** Asks again for the thumbnail of this card's file under a new address; a video also gets its frame drawn again. */
  const retry = (wasFor: string | null) => {
    if (src !== wasFor || loaded) return;
    tries = { src: wasFor, n: attempt + 1 };
    thumbLog.add('retry', { card: who(item), n: attempt + 1 });
    if (item.kind === 'video') requestFrame(item);
  };

  // Not every miss ends in an `error` event: a request dropped when a card is handed another file (a reorder, a
  // filter) can leave the picture neither loaded nor failed. So each address is checked a moment after it is set:
  // loaded after all, or asked for again, and shown as the kind's icon once the retries are spent.
  $effect(() => {
    const el = img;
    const wanted = shown;
    const base = src;
    if (!el || !wanted || item.missing || (item.kind !== 'image' && item.kind !== 'video')) return;
    thumbLog.add('src', { card: who(item), url: wanted.slice(-30), attempt, complete: el.complete, width: el.naturalWidth });
    const timer = setTimeout(() => {
      const state = { card: who(item), attempt, complete: el.complete, width: el.naturalWidth, opacity: getComputedStyle(el).opacity, shown: loadedSrc === wanted, current: el.getAttribute('src') === wanted };
      if (el.getAttribute('src') !== wanted || loadedSrc === wanted) {
        // Loaded but still invisible is the case to catch: the picture is there and the card shows nothing. (A GIF
        // that is playing hides its still on purpose.)
        if (state.shown && state.opacity === '0') {
          thumbLog.add('BLANK', { ...state, ...whyInvisible(el), request: timing(wanted) });
          // Show it by hand, without waiting for the class and its transition, until this address changes.
          el.style.transition = 'none';
          el.style.opacity = '1';
          revealed = true;
          requestAnimationFrame(() => thumbLog.add('revealed', { card: who(item), opacity: getComputedStyle(el).opacity }));
        }
        return;
      }
      if (el.complete && el.naturalWidth > 0) {
        thumbLog.add('late-ok', { ...state, request: timing(wanted) });
        loadedSrc = wanted;
        return;
      }
      // Off screen, a card has no reason to have its picture yet: that is not a failure.
      const box = el.getBoundingClientRect();
      if (box.bottom < 0 || box.top > innerHeight || box.right < 0 || box.left > innerWidth) {
        thumbLog.add('offscreen', state);
        return;
      }
      thumbLog.add('stalled', { ...state, request: timing(wanted) });
      if (attempt < RETRIES) retry(base);
      else {
        failedSrc = wanted;
        thumbLog.add('FALLBACK', { card: who(item) });
      }
    }, WATCH_MS);
    return () => {
      clearTimeout(timer);
      if (revealed) {
        el.style.removeProperty('transition');
        el.style.removeProperty('opacity');
        revealed = false;
      }
    };
  });

  /** An image that is already complete (from the cache) may never fire `load` for the address it was given. */
  const settled = (img: HTMLImageElement) => {
    if (img.complete && img.naturalWidth > 0 && img.getAttribute('src') === shown) loadedSrc = shown ?? undefined;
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
    <Icon name={item.missing ? 'close' : item.kind} size={iconSize} />
  {/if}
  {#if src && !failed}
    <img
      bind:this={img}
      class={{ tiny, covered: livePainted }}
      src={shown}
      alt=""
      draggable="false"
      {@attach settled}
      onload={(e) => {
        loadedSrc = e.currentTarget.getAttribute('src') ?? undefined;
        thumbLog.add('load', { card: who(item), attempt, width: (e.currentTarget as HTMLImageElement).naturalWidth, request: timing(shown) });
      }}
      onerror={(e) => {
        const wasFor = src;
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
  }
  img.covered {
    visibility: hidden;
  }
  img.live {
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
