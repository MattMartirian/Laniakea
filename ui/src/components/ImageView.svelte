<script lang="ts" module>
  /** Zoom limits, relative to "fit to screen" (GDD 7.2: a very wide zoom range). */
  export const MIN_ZOOM = 0.01;
  export const MAX_ZOOM = 100;
  /** "Fit" enlarges a small picture, but never past this many times its size. */
  export const MAX_FIT_UPSCALE = 10;

  /** The percentages the buttons and the + and - keys step through, from 1% to 10000%. */
  const ZOOM_LADDER = [
    1, 2, 3, 5, 7, 10, 15, 20, 25, 33, 50, 67, 75, 100, 125, 150, 200, 300, 400, 500, 700, 1000, 1500, 2000, 3000,
    5000, 7500, 10000,
  ].map((percent) => percent / 100);

  /** The next rung of the ladder above (`up`) or below the zoom; stays put at either end. */
  export function stepZoom(zoom: number, up: boolean): number {
    const EPS = 1e-6;
    if (up) return ZOOM_LADDER.find((z) => z > zoom + EPS) ?? MAX_ZOOM;
    return [...ZOOM_LADDER].reverse().find((z) => z < zoom - EPS) ?? MIN_ZOOM;
  }
</script>

<script lang="ts">
  /**
   * The image of the viewer: fit to screen, zoom around the pointer (wheel,
   * buttons, + and -), pan by dragging, rotate in quarter turns and pixel art
   * mode without smoothing (GDD 7.2). Only `transform` changes while zooming
   * or panning, so it stays cheap (V-03). The thumbnail shows first and the
   * full image replaces it once decoded.
   */
  import Preview from './Preview.svelte';
  import { api } from '../lib/api';
  import { settings } from '../lib/state/settings.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import type { Item } from '../lib/api/types';
  import { GifPlayer } from '../lib/gif-player';
  import type { Playable } from '../lib/playable';

  let {
    item,
    zoom = $bindable(1),
    rotation = $bindable(0),
    pixelArt = null,
    crispShown = $bindable(false),
    fill = false,
    zoomable = true,
    shown = $bindable(1),
    visitor = null,
    video = $bindable(),
    failed = $bindable(false),
    ontap,
  }: {
    item: Item;
    zoom?: number;
    rotation?: number;
    /** Hard pixels: on, off, or null to decide by the picture's size (the setting in Settings). */
    pixelArt?: boolean | null;
    /** Whether hard pixels are in use now, whoever chose them. */
    crispShown?: boolean;
    /** Fit the box even when that enlarges the picture (immersive full screen). */
    fill?: boolean;
    /** The wheel zooms and a drag moves the picture. Off, both do nothing (a press can still be a tap). */
    zoomable?: boolean;
    /** The size it is drawn at, as a share of its real pixels (1 is 100%). Set by the viewer's zoom and fit. */
    shown?: number;
    /** Another image shown on the right of a divider, over this one, with the same zoom and position. */
    visitor?: Item | null;
    /** The player of a video item, for the bar and the keys. */
    video?: Playable;
    /** A quick press and release on a video (not a drag). */
    ontap?: () => void;
    /** The file could not be shown (for a video: its format or codec is not supported). */
    failed?: boolean;
  } = $props();

  let box = $state<HTMLDivElement>();
  let boxWidth = $state(0);
  let boxHeight = $state(0);
  let panX = $state(0);
  let panY = $state(0);
  let loaded = $state(false);
  let dragging = $state(false);
  let dragStart = { x: 0, y: 0, panX: 0, panY: 0 };
  /** What the video itself reports once its header is read; until then the item's size is used. */
  let natural = $state<{ id: string; width: number; height: number } | null>(null);
  /** A video press that has not moved yet: if it ends soon and in place it is a tap, not a drag. */
  let press: { at: number; x: number; y: number } | null = null;
  const TAP_MS = 350;
  const TAP_SLOP = 5;

  const isVideo = $derived(item.kind === 'video');
  /** An animated GIF plays on a canvas with the controls of a video; a GIF of one frame stays an image. */
  const isGif = $derived(item.kind === 'image' && !item.missing && /\.gif$/i.test(item.name));
  let gif = $state<GifPlayer | null>(null);
  /** Something the bar drives: a video, or a GIF that has more than one frame. */
  const playable = $derived(isVideo || gif !== null);
  /** The browser scales a playing video on the GPU and ignores `image-rendering` there, so in pixel art mode the
   *  frames are drawn on a canvas, whose scaling it does respect, and the video itself is hidden. */
  let pixelCanvas = $state<HTMLCanvasElement>();
  const pixelVideo = $derived(isVideo && pixelArt === true);

  $effect(() => {
    const v = video;
    const canvas = pixelCanvas;
    if (!pixelVideo || !(v instanceof HTMLVideoElement) || !canvas) return;
    const context = canvas.getContext('2d');
    if (!context) return;
    const draw = () => {
      if (!v.videoWidth || v.readyState < 2) return;
      if (canvas.width !== v.videoWidth || canvas.height !== v.videoHeight) {
        canvas.width = v.videoWidth;
        canvas.height = v.videoHeight;
      }
      context.imageSmoothingEnabled = false;
      context.drawImage(v, 0, 0);
    };
    // Older engines have no per-frame callback; a plain animation frame does as well.
    const perFrame = typeof (v as { requestVideoFrameCallback?: unknown }).requestVideoFrameCallback === 'function';
    let handle = 0;
    let stopped = false;
    const follow = () => {
      if (stopped) return;
      draw();
      handle = perFrame ? v.requestVideoFrameCallback(follow) : requestAnimationFrame(follow);
    };
    follow();
    // A frame shown while paused (a seek, the first one) does not always call back.
    const events = ['seeked', 'loadeddata', 'pause', 'timeupdate'];
    for (const e of events) v.addEventListener(e, draw);
    return () => {
      stopped = true;
      if (perFrame) v.cancelVideoFrameCallback(handle);
      else cancelAnimationFrame(handle);
      for (const e of events) v.removeEventListener(e, draw);
    };
  });
  const contentWidth = $derived(isVideo && natural?.id === item.id ? natural.width : (gif?.width ?? item.width));
  const contentHeight = $derived(isVideo && natural?.id === item.id ? natural.height : (gif?.height ?? item.height));

  const src = $derived(api.fileUrl(item));

  // An animated GIF is opened by the window's own decoder. Until then (and for a still one) the image shows as usual.
  $effect(() => {
    const url = src;
    if (!isGif || !url) return;
    const abort = new AbortController();
    let mine: GifPlayer | null = null;
    void GifPlayer.open(url, abort.signal)
      .then((player) => {
        if (!player) return;
        if (abort.signal.aborted) player.dispose();
        else {
          mine = player;
          gif = player;
          video = player;
        }
      })
      .catch(() => undefined);
    return () => {
      abort.abort();
      mine?.dispose();
      mine = null;
      gif = null;
    };
  });

  /** Puts the canvas of a GIF in the page. */
  function show(canvas: HTMLCanvasElement) {
    return (node: HTMLElement) => {
      node.appendChild(canvas);
      return () => canvas.remove();
    };
  }
  const quarter = $derived(((rotation % 360) + 360) % 360);
  const sideways = $derived(quarter === 90 || quarter === 270);
  /** Scale that fits the whole image in the box. It does not enlarge the image unless `fill` is set. */
  const fit = $derived.by(() => {
    const w = sideways ? contentHeight : contentWidth;
    const h = sideways ? contentWidth : contentHeight;
    if (!w || !h || !boxWidth || !boxHeight) return 1;
    return Math.min(fill ? Infinity : MAX_FIT_UPSCALE, boxWidth / w, boxHeight / h);
  });
  const scale = $derived(fit * zoom);
  // Until the box and the picture have a size, `fit` is 1 and the picture would be drawn at its real size, then glide
  // to the fit once measured. So it stays invisible until the fit is known, and animates only after that: a zoom the
  // user asks for glides, the first placing does not.
  const placed = $derived(boxWidth > 0 && boxHeight > 0 && contentWidth > 0 && contentHeight > 0);
  let armed = $state(false);
  $effect(() => {
    if (!placed || armed) return;
    let frame = requestAnimationFrame(() => (frame = requestAnimationFrame(() => (armed = true))));
    return () => cancelAnimationFrame(frame);
  });
  $effect(() => {
    shown = scale;
  });
  /** Small pictures blown up show their pixels instead of a blur (the user's pixel-art switch forces it for any). */
  const smallPicture = $derived(!isVideo && settings.crispBelow > 0 && Math.max(contentWidth, contentHeight) <= settings.crispBelow);
  const crisp = $derived(pixelArt ?? smallPicture);
  $effect(() => {
    crispShown = crisp;
  });

  // Back to "fit" whenever zoom returns to it.
  $effect(() => {
    if (zoom === 1) {
      panX = 0;
      panY = 0;
    }
  });

  /** Puts the image back in the middle without touching the zoom. */
  export function center(): void {
    panX = 0;
    panY = 0;
  }

  /** One rung of the zoom ladder up or down, counted in real pixels (the ladder is the percentage shown). */
  export function zoomStep(up: boolean): void {
    zoomTo(stepZoom(scale, up) / fit);
  }

  /** The picture at its real size, one pixel to a pixel (100%), around the point (x, y) from the center. */
  export function actualSize(x = 0, y = 0): void {
    zoomTo(1 / fit, x, y);
  }

  /** Changes zoom keeping the point at (x, y) from the box center still. */
  export function zoomTo(next: number, x = 0, y = 0): void {
    const clamped = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, next));
    const ratio = clamped / zoom;
    panX = x - (x - panX) * ratio;
    panY = y - (y - panY) * ratio;
    zoom = clamped;
  }

  function onWheel(event: WheelEvent): void {
    if (!box) return;
    event.preventDefault();
    if (!zoomable) return;
    const rect = box.getBoundingClientRect();
    const factor = Math.exp(-event.deltaY * 0.0015);
    zoomTo(zoom * factor, event.clientX - rect.left - rect.width / 2, event.clientY - rect.top - rect.height / 2);
  }

  /**
   * A zoom animates through a CSS transition while the state already holds its end value. Dragging turns
   * the transition off, which would make the image jump to that end value. Take the animated position,
   * size included, as the new state first, so the drag starts exactly where the image is on screen.
   */
  function settleAnimation(): void {
    const image = box?.querySelector<HTMLElement>('.image');
    if (!image) return;
    const matrix = new DOMMatrixReadOnly(getComputedStyle(image).transform);
    const shown = Math.hypot(matrix.a, matrix.b);
    if (!(shown > 0) || fit <= 0) return;
    const x = matrix.e + contentWidth / 2;
    const y = matrix.f + contentHeight / 2;
    if (Math.abs(shown - scale) < 1e-9 && Math.abs(x - panX) < 0.01 && Math.abs(y - panY) < 0.01) return;
    zoom = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, shown / fit));
    panX = x;
    panY = y;
  }

  function onPointerDown(event: PointerEvent): void {
    if (event.button !== 0) return;
    settleAnimation();
    dragging = true;
    dragStart = { x: event.clientX, y: event.clientY, panX, panY };
    press = playable ? { at: performance.now(), x: event.clientX, y: event.clientY } : null;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }

  function onPointerMove(event: PointerEvent): void {
    if (!dragging) return;
    // A video press only becomes a drag once the pointer has really moved.
    if (press) {
      if (Math.hypot(event.clientX - press.x, event.clientY - press.y) < TAP_SLOP) return;
      press = null;
    }
    if (!zoomable) return;
    panX = dragStart.panX + event.clientX - dragStart.x;
    panY = dragStart.panY + event.clientY - dragStart.y;
  }

  function onPointerUp(): void {
    if (press && performance.now() - press.at < TAP_MS) ontap?.();
    press = null;
    dragging = false;
  }

  // The comparison: where the divider is, as a fraction of the box's width.
  let split = $state(0.5);
  let dividing = $state(false);
  const visitorSrc = $derived(visitor && !isVideo ? api.fileUrl(visitor) : null);
  const transformCss = $derived(`translate(-50%, -50%) translate(${panX}px, ${panY}px) rotate(${rotation}deg) scale(${scale})`);

  function moveDivider(event: PointerEvent): void {
    if (!dividing || !box) return;
    const rect = box.getBoundingClientRect();
    split = Math.min(0.98, Math.max(0.02, (event.clientX - rect.left) / rect.width));
  }

  function onDividerKey(event: KeyboardEvent): void {
    const step = event.shiftKey ? 0.1 : 0.02;
    if (event.key === 'ArrowLeft') split = Math.max(0.02, split - step);
    else if (event.key === 'ArrowRight') split = Math.min(0.98, split + step);
    else if (event.key === 'Home') split = 0.02;
    else if (event.key === 'End') split = 0.98;
    else return;
    event.preventDefault();
  }

  function onDoubleClick(event: MouseEvent): void {
    if (!box || !zoomable) return;
    const rect = box.getBoundingClientRect();
    // Fit and real size take turns; when they are the same size, the second click doubles it.
    if (zoom !== 1) zoomTo(1);
    else if (Math.abs(fit - 1) > 0.01) actualSize(event.clientX - rect.left - rect.width / 2, event.clientY - rect.top - rect.height / 2);
    else zoomTo(2, event.clientX - rect.left - rect.width / 2, event.clientY - rect.top - rect.height / 2);
  }
</script>

<div
  bind:this={box}
  bind:clientWidth={boxWidth}
  bind:clientHeight={boxHeight}
  class={['box', { dragging }]}
  role="presentation"
  onwheel={onWheel}
  onpointerdown={onPointerDown}
  onpointermove={onPointerMove}
  onpointerup={onPointerUp}
  onpointercancel={() => {
    press = null;
    dragging = false;
  }}
  ondblclick={onDoubleClick}
>
  {#if !src || failed}
    <div class="placeholder" style:--ratio={contentWidth / contentHeight}>
      <Preview {item} iconSize={48} still badge={false} />
    </div>
  {:else}
    <div
      class={['image', { pixelArt: crisp, armed }]}
      style:width={`${contentWidth}px`}
      style:height={`${contentHeight}px`}
      style:transform={transformCss}
      style:visibility={placed ? undefined : 'hidden'}
    >
      {#if isVideo}
        <!-- No native controls: they would take the wheel and the drag. The bar below the stage drives it. -->
        <!-- svelte-ignore a11y_media_has_caption (subtitles are not supported yet) -->
        <video
          bind:this={video}
          class={{ loaded: true, hidden: pixelVideo }}
          {src}
          poster={api.thumbUrl(item) ?? undefined}
          preload="metadata"
          playsinline
          disablepictureinpicture
          disableremoteplayback
          draggable="false"
          onloadedmetadata={(e) => {
            const v = e.currentTarget;
            if (v.videoWidth > 0 && v.videoHeight > 0) natural = { id: item.id, width: v.videoWidth, height: v.videoHeight };
          }}
          onerror={() => (failed = true)}
        ></video>
        {#if pixelVideo}<canvas bind:this={pixelCanvas} class="pixels"></canvas>{/if}
      {:else if gif}
        <div class="gif" {@attach show(gif.canvas)}></div>
      {:else}
        {#if !loaded}
          <Preview {item} iconSize={48} still badge={false} />
        {/if}
        <img
          class={{ loaded }}
          {src}
          alt={item.title}
          decoding="async"
          draggable="false"
          onload={(e) => {
            // The thumbnail goes only when the full picture can be drawn, so nothing flickers between the two.
            const image = e.currentTarget as HTMLImageElement;
            image.decode().then(
              () => (loaded = true),
              () => (loaded = true),
            );
          }}
          onerror={() => (failed = true)}
        />
      {/if}
    </div>
  {/if}
  {#if visitorSrc}
    <!-- The visitor is clipped to the right of the divider in screen space; inside, it moves exactly as the image does. -->
    <div class="visitor" style:clip-path={`inset(0 0 0 ${split * 100}%)`}>
      <div
        class={['image', { pixelArt: crisp }]}
        style:width={`${contentWidth}px`}
        style:height={`${contentHeight}px`}
        style:transform={transformCss}
      >
        <img class="visitor-img" src={visitorSrc} alt="" decoding="async" draggable="false" />
      </div>
    </div>
    <div class="divider" style:left={`${split * 100}%`}>
      <span class="line"></span>
      <button
        class="grip"
        type="button"
        role="slider"
        aria-label={t('compare.divider')}
        aria-valuemin="0"
        aria-valuemax="100"
        aria-valuenow={Math.round(split * 100)}
        onpointerdown={(e) => {
          e.stopPropagation();
          dividing = true;
          (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
        }}
        onpointermove={moveDivider}
        onpointerup={() => (dividing = false)}
        onpointercancel={() => (dividing = false)}
        ondblclick={(e) => e.stopPropagation()}
        onkeydown={onDividerKey}
      ></button>
    </div>
  {/if}
</div>

<style>
  .visitor {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
  }
  /* Opaque, so the bars around a visitor of another shape do not show the main image through. */
  .visitor :global(.image) {
    background: var(--surface-1, #0b0d14);
  }
  .visitor-img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
    opacity: 1;
  }
  .divider {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 0;
    z-index: 3;
  }
  .divider .line {
    position: absolute;
    top: 0;
    bottom: 0;
    left: -1px;
    width: 2px;
    background: var(--accent);
    box-shadow: 0 0 0 1px rgb(0 0 0 / 0.4);
    pointer-events: none;
  }
  .grip {
    position: absolute;
    top: 50%;
    left: -14px;
    width: 28px;
    height: 44px;
    padding: 0;
    border: 2px solid var(--accent);
    border-radius: 14px;
    background: rgb(10 12 20 / 0.85);
    cursor: ew-resize;
    touch-action: none;
    translate: 0 -50%;
  }
  .grip:focus-visible {
    outline: 2px solid #fff;
  }
  .box {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    touch-action: none;
    container-type: size;
  }
  .box {
    cursor: grab;
  }
  .box.dragging {
    cursor: grabbing;
  }
  .image {
    position: absolute;
    top: 50%;
    left: 50%;
    transform-origin: center;
    will-change: transform;
  }
  .image.armed {
    transition: transform var(--m-micro) ease-out;
  }
  .dragging .image {
    transition: none;
  }
  .image > :global(.preview) {
    position: absolute;
    inset: 0;
  }
  video {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    background: #000;
  }
  video.hidden {
    opacity: 0;
  }
  .gif {
    position: absolute;
    inset: 0;
  }
  .gif :global(canvas) {
    width: 100%;
    height: 100%;
  }
  .pixelArt .gif :global(canvas) {
    image-rendering: pixelated;
  }
  .pixels {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    image-rendering: pixelated;
    pointer-events: none;
  }
  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 0;
  }
  img.loaded {
    opacity: 1;
  }
  .pixelArt img {
    image-rendering: pixelated;
  }
  .placeholder {
    position: absolute;
    top: 50%;
    left: 50%;
    width: min(100cqw, 100cqh * var(--ratio));
    aspect-ratio: var(--ratio);
    transform: translate(-50%, -50%);
    border-radius: var(--radius-m);
    overflow: hidden;
  }
</style>
