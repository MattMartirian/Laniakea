<script lang="ts" module>
  /** Zoom limits, relative to "fit to screen" (GDD 7.2: a very wide zoom range). */
  export const MIN_ZOOM = 0.01;
  export const MAX_ZOOM = 100;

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
  import type { Item } from '../lib/api/types';

  let {
    item,
    zoom = $bindable(1),
    rotation = $bindable(0),
    pixelArt = false,
  }: { item: Item; zoom?: number; rotation?: number; pixelArt?: boolean } = $props();

  let box = $state<HTMLDivElement>();
  let boxWidth = $state(0);
  let boxHeight = $state(0);
  let panX = $state(0);
  let panY = $state(0);
  let loaded = $state(false);
  let failed = $state(false);
  let dragging = $state(false);
  let dragStart = { x: 0, y: 0, panX: 0, panY: 0 };

  const src = $derived(api.fileUrl(item));
  const quarter = $derived(((rotation % 360) + 360) % 360);
  const sideways = $derived(quarter === 90 || quarter === 270);
  /** Scale that fits the whole image in the box, never enlarging it. */
  const fit = $derived.by(() => {
    const w = sideways ? item.height : item.width;
    const h = sideways ? item.width : item.height;
    if (!w || !h || !boxWidth || !boxHeight) return 1;
    return Math.min(1, boxWidth / w, boxHeight / h);
  });
  const scale = $derived(fit * zoom);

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
    const x = matrix.e + item.width / 2;
    const y = matrix.f + item.height / 2;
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
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }

  function onPointerMove(event: PointerEvent): void {
    if (!dragging) return;
    panX = dragStart.panX + event.clientX - dragStart.x;
    panY = dragStart.panY + event.clientY - dragStart.y;
  }

  function onDoubleClick(event: MouseEvent): void {
    if (!box) return;
    const rect = box.getBoundingClientRect();
    if (zoom !== 1) zoomTo(1);
    else zoomTo(1 / fit > 1 ? 1 / fit : 2, event.clientX - rect.left - rect.width / 2, event.clientY - rect.top - rect.height / 2);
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
  onpointerup={() => (dragging = false)}
  onpointercancel={() => (dragging = false)}
  ondblclick={onDoubleClick}
>
  {#if !src || failed}
    <div class="placeholder" style:--ratio={item.width / item.height}>
      <Preview {item} iconSize={48} />
    </div>
  {:else}
    <div
      class={['image', { pixelArt }]}
      style:width={`${item.width}px`}
      style:height={`${item.height}px`}
      style:transform={`translate(-50%, -50%) translate(${panX}px, ${panY}px) rotate(${rotation}deg) scale(${scale})`}
    >
      {#if !loaded}
        <Preview {item} iconSize={48} />
      {/if}
      <img
        class={{ loaded }}
        {src}
        alt={item.title}
        decoding="async"
        draggable="false"
        onload={() => (loaded = true)}
        onerror={() => (failed = true)}
      />
    </div>
  {/if}
</div>

<style>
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
    transition: transform var(--m-micro) ease-out;
    will-change: transform;
  }
  .dragging .image {
    transition: none;
  }
  .image > :global(.preview) {
    position: absolute;
    inset: 0;
  }
  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 0;
    transition: opacity var(--m-micro) ease-out;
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
