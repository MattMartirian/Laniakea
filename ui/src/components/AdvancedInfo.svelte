<script lang="ts">
  /**
   * The advanced mode of the detail panel: the colour histogram of the picture on screen and, for a photo, its
   * camera data. Both are worked out when shown and kept nowhere: the histogram from the thumbnail (or the frame
   * of a video), the camera data from the media worker through the service.
   */
  import { api } from '../lib/api';
  import type { ExifEntry, Item } from '../lib/api/types';
  import { histogram, scaleTop, type Histogram } from '../lib/histogram';
  import { t } from '../lib/i18n/index.svelte';

  let { item, video }: { item: Item; video?: HTMLVideoElement } = $props();

  const SIDE = 256;
  /**
   * What decides the work, as plain values: giving a file a tag replaces the `item` object with a new one for the same file,
   * and that must not clear the histogram or ask for the camera data again.
   */
  const id = $derived(item.id);
  const kind = $derived(item.kind);
  const thumb = $derived(api.thumbUrl(item));
  /** Camera data already read, so coming back to a file does not ask again. */
  const exifCache = new Map<string, ExifEntry[]>();
  let canvas = $state<HTMLCanvasElement>();
  let hist = $state<Histogram | null>(null);
  let entries = $state<ExifEntry[] | null>(null);

  /** The histogram of whatever the canvas is given. Reading is blocked for a picture from another origin: none are. */
  function analyse(source: CanvasImageSource, width: number, height: number): void {
    if (width <= 0 || height <= 0) return;
    const scale = Math.min(1, SIDE / Math.max(width, height));
    const work = document.createElement('canvas');
    work.width = Math.max(1, Math.round(width * scale));
    work.height = Math.max(1, Math.round(height * scale));
    const ctx = work.getContext('2d', { willReadFrequently: true });
    if (!ctx) return;
    ctx.drawImage(source, 0, 0, work.width, work.height);
    try {
      hist = histogram(ctx.getImageData(0, 0, work.width, work.height).data);
    } catch {
      hist = null;
    }
  }

  // An image: its thumbnail, loaded again here. A video: the frame on screen, when it changes.
  $effect(() => {
    hist = null;
    if (kind === 'video' || kind === 'audio') return;
    const url = thumb;
    if (!url) return;
    let alive = true;
    const img = new Image();
    img.onload = () => alive && analyse(img, img.naturalWidth, img.naturalHeight);
    img.src = url;
    return () => {
      alive = false;
      img.onload = null;
    };
  });

  $effect(() => {
    const player = video;
    if (kind !== 'video' || !player) return;
    let last = 0;
    const update = () => {
      const now = performance.now();
      // While it plays, a few times a second is plenty.
      if (now - last < 400 || player.readyState < 2) return;
      last = now;
      analyse(player, player.videoWidth, player.videoHeight);
    };
    const events = ['loadeddata', 'seeked', 'pause', 'timeupdate'] as const;
    for (const e of events) player.addEventListener(e, update);
    last = -1e9;
    update();
    return () => {
      for (const e of events) player.removeEventListener(e, update);
    };
  });

  $effect(() => {
    if (kind !== 'image') {
      entries = null;
      return;
    }
    const cached = exifCache.get(id);
    entries = cached ?? null;
    if (cached) return;
    let alive = true;
    api
      .itemExif(id)
      .then((list) => {
        exifCache.set(id, list);
        if (alive) entries = list;
      })
      .catch(() => alive && (entries = []));
    return () => {
      alive = false;
    };
  });

  // Draws the histogram: brightness as a grey fill, the three colours as lines over it.
  $effect(() => {
    const h = hist;
    const el = canvas;
    if (!el) return;
    const ctx = el.getContext('2d');
    if (!ctx) return;
    ctx.clearRect(0, 0, el.width, el.height);
    if (!h || h.count === 0) return;
    const top = scaleTop(h) || 1;
    const bar = (value: number) => Math.min(1, value / top) * (el.height - 2);
    const line = (channel: number[], colour: string, fill: boolean) => {
      ctx.beginPath();
      ctx.moveTo(0, el.height);
      for (let i = 0; i < 256; i++) ctx.lineTo((i / 255) * el.width, el.height - bar(channel[i]));
      ctx.lineTo(el.width, el.height);
      if (fill) {
        ctx.fillStyle = colour;
        ctx.fill();
      } else {
        ctx.strokeStyle = colour;
        ctx.lineWidth = 1.2;
        ctx.stroke();
      }
    };
    line(h.luma, 'rgb(200 205 220 / 0.35)', true);
    line(h.r, 'rgb(255 90 90 / 0.9)', false);
    line(h.g, 'rgb(90 220 120 / 0.9)', false);
    line(h.b, 'rgb(100 150 255 / 0.9)', false);
  });
</script>

<section class="advanced" aria-label={t('viewer.advanced.title')}>
  <h4>{t('viewer.advanced.title')}</h4>
  <h5>{t('viewer.histogram')}</h5>
  <canvas bind:this={canvas} width="256" height="90" aria-hidden="true"></canvas>
  {#if !hist}<p class="note">{t('viewer.histogram.none')}</p>{/if}
  {#if item.kind === 'image'}
    <h5>{t('viewer.exif')}</h5>
    {#if entries === null}
      <p class="note">{t('viewer.exif.loading')}</p>
    {:else if entries.length === 0}
      <p class="note">{t('viewer.exif.none')}</p>
    {:else}
      <dl>
        {#each entries as entry (entry.key)}
          <dt>{t(`exif.${entry.key}`)}</dt>
          <dd>{entry.value}</dd>
        {/each}
      </dl>
    {/if}
  {/if}
</section>

<style>
  .advanced {
    margin-top: 18px;
  }
  h4 {
    margin: 0 0 8px;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: rgb(255 255 255 / 0.6);
  }
  h5 {
    margin: 10px 0 4px;
    font-size: 12.5px;
    font-weight: 600;
  }
  canvas {
    display: block;
    width: 100%;
    height: 90px;
    border-radius: 6px;
    background: rgb(0 0 0 / 0.35);
  }
  .note {
    margin: 4px 0 0;
    font-size: 12.5px;
    color: rgb(255 255 255 / 0.6);
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 3px 12px;
    margin: 0;
    font-size: 13px;
  }
  dt {
    color: rgb(255 255 255 / 0.6);
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
