<script lang="ts">
  /**
   * A galaxy of the files: every file is a star, placed from its id, the whole
   * slowly turning. Drag to turn it, scroll to come closer, point at a star to
   * see the file. A prototype for looks, not for work: the canvas draws every
   * star each frame, fine for thousands, not yet for a hundred thousand.
   */
  import { onMount } from 'svelte';
  import Icon from './Icon.svelte';
  import { api } from '../lib/api';
  import type { Item, ItemKind, ItemQuery } from '../lib/api/types';
  import ItemDetails from './ItemDetails.svelte';
  import { formatSize } from '../lib/format';
  import { clusterStars, starFor, type Star } from '../lib/galaxy-layout';
  import { t } from '../lib/i18n/index.svelte';
  import { motion } from '../lib/motion/index.svelte';
  import { galaxy } from '../lib/state/galaxy.svelte';
  import { library } from '../lib/state/library.svelte';
  import { view } from '../lib/state/view.svelte';
  import { viewer } from '../lib/state/viewer.svelte';

  let { demo = false }: { demo?: boolean } = $props();

  /** Most stars drawn for a real folder. */
  const LIMIT = 4000;
  const KIND_COLOR: Record<string, string> = {
    image: '#aeb8ff',
    video: '#ffadc1',
    audio: '#8fe6d3',
    link: '#f5d590',
  };

  interface Entry {
    item: Item;
    star: Star;
    /** Position among the folder's items, for opening it in the viewer. */
    index: number;
    /** 0 (smallest file here) to 1 (largest), on a log scale: the star's size. */
    weight: number;
    /** 0 (oldest file here) to 1 (newest): the star's brightness. */
    fresh: number;
  }

  let canvas = $state<HTMLCanvasElement>();
  let box = $state<HTMLDivElement>();
  let entries = $state.raw<Entry[]>([]);
  let loading = $state(true);
  let hovered = $state.raw<Entry | null>(null);
  let tip = $state({ x: 0, y: 0 });
  /** The star the camera is circling, shown big with its file beside it. */
  let focus = $state.raw<Entry | null>(null);
  /** 0 (whole galaxy) to 1 (close on the focused star), eased every frame. */
  let focusAmt = 0;
  let focusAt = { x: 0, y: 0, z: 0 };
  let moved = 0;
  /** Previews on screen: each grows towards 1 while pointed at and shrinks towards 0 after. */
  type Card = { entry: Entry; x: number; y: number; s: number };
  let cards = $state.raw<Card[]>([]);

  const title = $derived(demo ? t('galaxy.demo') : (library.current?.name ?? t('zone.root')));

  // --- the made-up galaxy ----------------------------------------------------
  const WORDS = ['ember', 'orbit', 'fox', 'lantern', 'moss', 'cloud', 'stone', 'tide', 'window', 'meadow', 'copper', 'signal', 'quiet', 'harbor', 'knight', 'garden'];
  const KINDS: ItemKind[] = ['image', 'image', 'image', 'image', 'video', 'audio', 'link', 'note'];
  function demoEntries(count: number): Entry[] {
    const out: Entry[] = [];
    for (let i = 0; i < count; i++) {
      const id = `demo-${i}`;
      const a = WORDS[(i * 7) % WORDS.length];
      const b = WORDS[(i * 13 + 5) % WORDS.length];
      const kind = KINDS[i % KINDS.length];
      const item = { id, zone: 'public', title: `${a} ${b}`, name: `${a}-${b}`, kind, size: Math.round(2000 * Math.pow(10, 4 * (((i * 2654435761) >>> 0) / 4294967296))), modified: Date.now() - (((i * 40503) >>> 0) % 1000) * 0.73 * 86400000, tags: [], width: 4, height: 3 } as Item;
      out.push({ item, star: starFor(id), index: i, weight: 0, fresh: 0 });
    }
    return weighed(out);
  }

  /** Sets each star's weight from its file's size, spread over the sizes present. */
  function weighed(list: Entry[]): Entry[] {
    const logs = list.map((e) => Math.log(1 + e.item.size));
    const lo = Math.min(...logs);
    const hi = Math.max(...logs);
    const times = list.map((e) => e.item.modified);
    const oldest = Math.min(...times);
    const newest = Math.max(...times);
    return list.map((e, i) => ({
      ...e,
      weight: hi > lo ? (logs[i] - lo) / (hi - lo) : 0.5,
      fresh: newest > oldest ? (times[i] - oldest) / (newest - oldest) : 1,
    }));
  }

  // --- the folder's own galaxy -----------------------------------------------
  async function folderEntries(): Promise<Entry[]> {
    const query: ItemQuery = {
      folderId: library.currentId,
      text: library.text,
      tags: library.tags.map((f) => ({ ...f })),
      sort: view.sort,
      deep: view.subitems === 'on',
    };
    const page = await api.listItems(query, 0, LIMIT);
    // A few files form a loose cluster; many form the spiral.
    const few = page.items.length < 60 ? clusterStars(page.items.map((i) => i.id)) : null;
    return weighed(
      page.items.map((item, index) => ({ item, star: few ? few[index] : starFor(item.id), index, weight: 0, fresh: 0 })),
    );
  }

  // --- turning ---------------------------------------------------------------
  let yaw = 0.4;
  let pitch = 0.9;
  let zoom = 1;
  let drag: { x: number; y: number; at: number } | null = null;
  /** Spin in radians per second; a flick keeps going and eases down to the slow drift. */
  let spinYaw = 0.045;
  let spinPitch = 0;
  let dir = 1;
  const DRIFT = 0.045;
  /** How fast the camera circles a focused star, in radians a second. */
  const ORBIT = 0.12;
  const PANEL = 300;
  /** Where the middle of the galaxy sits, moved by dragging with the wheel pressed. */
  let panX = 0;
  let panY = 0;
  let panning: { x: number; y: number } | null = null;
  let pointer: { x: number; y: number } | null = null;
  let projected: { e: Entry; x: number; y: number; r: number; depth: number }[] = [];

  /** The example galaxy is a switch; the folder's galaxy is a view and is left by choosing another. */
  function close(): void {
    galaxy.demo = false;
  }

  /** Moves every preview a share of the way to its goal, so quick passes never jump. */
  function stepCards(dt: number, over: { e: Entry; x: number; y: number } | null): void {
    const k = motion.duration('micro') === 0 ? 1 : 1 - Math.exp(-dt * 14);
    let list = cards;
    if (over && !list.some((c) => c.entry === over.e)) list = [...list, { entry: over.e, x: over.x, y: over.y, s: 0 }];
    let changed = list !== cards;
    const next: Card[] = [];
    for (const c of list) {
      const goal = over && c.entry === over.e ? 1 : 0;
      if (goal === 1) {
        c.x = over!.x;
        c.y = over!.y;
      }
      const s = c.s + (goal - c.s) * k;
      if (Math.abs(s - c.s) > 0.0005) changed = true;
      if (goal === 0 && s < 0.01) {
        changed = true;
        continue;
      }
      next.push({ ...c, s });
    }
    if (changed) cards = next;
  }

  function frame(now: number, last: number): void {
    const cv = canvas;
    if (!cv) return;
    const dt = Math.min(0.05, (now - last) / 1000);
    const ctx = cv.getContext('2d');
    if (!ctx) return;
    const dpr = window.devicePixelRatio || 1;
    const w = cv.clientWidth;
    const h = cv.clientHeight;
    if (cv.width !== Math.round(w * dpr) || cv.height !== Math.round(h * dpr)) {
      cv.width = Math.round(w * dpr);
      cv.height = Math.round(h * dpr);
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);

    if (!drag) {
      // After a flick the spin keeps its direction and eases down to the slow drift,
      // which itself rests while you point at a star.
      const rest = !motion.allowsMovement ? 0 : focus ? ORBIT : hovered ? 0 : dir * DRIFT;
      const ease = Math.min(1, dt * 1.4);
      spinYaw += (rest - spinYaw) * ease;
      spinPitch += (0 - spinPitch) * Math.min(1, dt * 2.2);
      yaw += spinYaw * dt;
      pitch += spinPitch * dt;
    }

    const goal = focus ? 1 : 0;
    focusAmt = motion.duration('view') === 0 ? goal : focusAmt + (goal - focusAmt) * Math.min(1, dt * 3.2);
    if (Math.abs(goal - focusAmt) < 0.0005) focusAmt = goal;
    const fa = focusAmt;
    if (focus) {
      // Picking another star while close in: the camera glides over to it instead of jumping.
      const k = fa < 0.02 || motion.duration('view') === 0 ? 1 : 1 - Math.exp(-dt * 3.2);
      focusAt = {
        x: focusAt.x + (focus.star.x - focusAt.x) * k,
        y: focusAt.y + (focus.star.y - focusAt.y) * k,
        z: focusAt.z + (focus.star.z - focusAt.z) * k,
      };
    }
    // Flying in spreads the stars apart; only the focused one grows, the rest keep their size.
    const scale = (Math.min(w, h) / 2.3) * zoom * (1 + fa * 3.5);
    const cy = Math.cos(yaw);
    const sy = Math.sin(yaw);
    const cp = Math.cos(pitch);
    const sp = Math.sin(pitch);

    // The bright core.
    const mx = w / 2 + panX * (1 - fa) - fa * (PANEL / 2);
    const my = h / 2 + panY * (1 - fa);
    const glow = ctx.createRadialGradient(mx, my, 0, mx, my, scale * (entries.length < 60 ? 0.32 : 0.5));
    glow.addColorStop(0, `rgba(160, 175, 255, ${0.28 * (1 - fa)})`);
    glow.addColorStop(1, 'rgba(160, 175, 255, 0)');
    ctx.fillStyle = glow;
    ctx.fillRect(0, 0, w, h);

    projected = [];
    for (const e of entries) {
      const x = e.star.x - focusAt.x * fa;
      const y = e.star.y - focusAt.y * fa;
      const z = e.star.z - focusAt.z * fa;
      const x1 = x * cy - z * sy;
      const z1 = x * sy + z * cy;
      const y2 = y * cp - z1 * sp;
      const z2 = y * sp + z1 * cp;
      const persp = 1 / (1 - z2 * 0.35);
      projected.push({
        e,
        x: mx + x1 * scale * persp,
        y: my + y2 * scale * persp,
        r: persp,
        depth: z2,
      });
    }
    projected.sort((a, b) => a.depth - b.depth);

    // Few stars get bigger, so a small folder still reads as a galaxy.
    const base = entries.length < 60 ? 8 : entries.length < 600 ? 3.2 : 1.8;
    let over: (typeof projected)[number] | null = null;
    let best = 1e9;
    ctx.globalCompositeOperation = 'lighter';
    for (const p of projected) {
      // A bigger file is a bigger star; the middle one of a small cluster gets a little extra.
      const isFocus = !!focus && p.e.item.id === focus.item.id;
      const size = base * p.r * (0.5 + 1.5 * p.e.weight) * (p.e.star.core ? 1.25 : 1) * (isFocus ? 1 + fa * 7 : 1);
      const color = KIND_COLOR[p.e.item.kind] ?? '#cfd3df';
      // Newer files shine more and have a soft halo; older ones dim but never vanish.
      const shine = isFocus ? 1 : 0.3 + 0.7 * p.e.fresh;
      const depthAlpha = Math.max(0.25, Math.min(1, 0.55 + p.depth * 0.5)) * (isFocus ? 1 : 1 - 0.35 * fa);
      ctx.fillStyle = color;
      if (isFocus) {
        ctx.globalAlpha = 0.18 * fa;
        ctx.beginPath();
        ctx.arc(p.x, p.y, size * 1.7, 0, Math.PI * 2);
        ctx.fill();
      } else if (p.e.fresh > 0.5) {
        ctx.globalAlpha = depthAlpha * (p.e.fresh - 0.5) * 0.22;
        ctx.beginPath();
        ctx.arc(p.x, p.y, size * 2.4, 0, Math.PI * 2);
        ctx.fill();
      }
      ctx.globalAlpha = depthAlpha * shine;
      if (isFocus && fa > 0.05) {
        // Close up, the star is a lit sphere: bright on one side, deep on the other.
        const lit = ctx.createRadialGradient(p.x - size * 0.35, p.y - size * 0.35, size * 0.1, p.x, p.y, size);
        lit.addColorStop(0, '#ffffff');
        lit.addColorStop(0.35, color);
        lit.addColorStop(1, 'rgba(20, 24, 40, 0.9)');
        ctx.fillStyle = lit;
      }
      ctx.beginPath();
      ctx.arc(p.x, p.y, size, 0, Math.PI * 2);
      ctx.fill();
      if (pointer && !isFocus) {
        const d = Math.hypot(pointer.x - p.x, pointer.y - p.y);
        if (d < Math.max(9, size + 5) && d < best) {
          best = d;
          over = p;
        }
      }
    }
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = 'source-over';
    if (over) {
      ctx.strokeStyle = '#ffffff';
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.arc(over.x, over.y, base * over.r * 1.6 + 3, 0, Math.PI * 2);
      ctx.stroke();
    }
    const next = over?.e ?? null;
    if (next !== hovered) hovered = next;
    if (over) tip = { x: over.x, y: over.y };
    stepCards(dt, focus ? null : over);

    requestAnimationFrame((n) => frame(n, now));
  }

  function onMove(event: PointerEvent): void {
    const rect = canvas!.getBoundingClientRect();
    pointer = { x: event.clientX - rect.left, y: event.clientY - rect.top };
    if (panning) {
      panX += event.clientX - panning.x;
      panY += event.clientY - panning.y;
      panning = { x: event.clientX, y: event.clientY };
    } else if (drag) {
      // Turns without end, in any direction; the speed of the hand is remembered for the release.
      moved += Math.hypot(event.clientX - drag.x, event.clientY - drag.y);
      const dtMs = Math.max(8, event.timeStamp - drag.at);
      const dYaw = (event.clientX - drag.x) * -0.006;
      const dPitch = (event.clientY - drag.y) * -0.004;
      yaw += dYaw;
      pitch += dPitch;
      spinYaw += ((dYaw / dtMs) * 1000 - spinYaw) * 0.5;
      spinPitch += ((dPitch / dtMs) * 1000 - spinPitch) * 0.5;
      if (Math.abs(spinYaw) > 0.1) dir = Math.sign(spinYaw);
      drag = { x: event.clientX, y: event.clientY, at: event.timeStamp };
    }
  }

  function onDown(event: PointerEvent): void {
    if (event.button === 1) {
      // The wheel pressed and dragged moves the galaxy sideways and up or down.
      event.preventDefault();
      panning = { x: event.clientX, y: event.clientY };
      canvas?.setPointerCapture(event.pointerId);
      return;
    }
    if (event.button !== 0) return;
    moved = 0;
    drag = { x: event.clientX, y: event.clientY, at: event.timeStamp };
    spinYaw = 0;
    spinPitch = 0;
    canvas?.setPointerCapture(event.pointerId);
  }
  function onUp(event: PointerEvent): void {
    panning = null;
    // Holding still before letting go means no flick.
    if (drag && event.timeStamp - drag.at > 90) {
      spinYaw = 0;
      spinPitch = 0;
    }
    drag = null;
  }
  function onClick(): void {
    // A drag that ends over the canvas is not a click.
    if (moved > 4) return;
    // A star: the camera flies in and circles it. Empty space: back out.
    if (hovered) focus = hovered;
    else focus = null;
  }
  /** The file in the usual screen: the viewer, over the galaxy that stays underneath. */
  function openFocused(): void {
    if (focus && !demo) viewer.index = focus.index;
  }
  function onWheel(event: WheelEvent): void {
    event.preventDefault();
    zoom = Math.max(0.5, Math.min(4, zoom * Math.exp(-event.deltaY * 0.0012)));
  }
  function onKey(event: KeyboardEvent): void {
    if (event.key !== 'Escape') return;
    if (focus) {
      event.stopPropagation();
      focus = null;
    } else if (demo) {
      event.stopPropagation();
      close();
    }
  }

  // The folder's galaxy follows the folder, the search and the sort.
  $effect(() => {
    void [library.currentId, library.text, library.tags, view.sort, view.subitems, library.version];
    const isDemo = demo;
    let cancelled = false;
    void (async () => {
      const list = isDemo ? demoEntries(1500) : await folderEntries();
      if (cancelled) return;
      entries = list;
      focus = null;
      loading = false;
    })();
    return () => {
      cancelled = true;
    };
  });

  onMount(() => {
    box?.focus();
    const start = performance.now();
    requestAnimationFrame((n) => frame(n, start));
  });

  const tipLeft = (x: number) => Math.min(x + 18, (canvas?.clientWidth ?? 600) - 220);
  const tipTop = (y: number) => Math.max(8, Math.min(y - 30, (canvas?.clientHeight ?? 400) - 190));
</script>

<div
  bind:this={box}
  class="galaxy"
  role="dialog"
  aria-modal="true"
  aria-label={title}
  tabindex="-1"
  onkeydown={onKey}
>
  <header>
    <span class="title">{title}</span>
    <span class="hint">{t('galaxy.hint')}</span>
    {#if demo}
      <button class="btn icon" type="button" aria-label={t('galaxy.close')} onclick={close}>
        <Icon name="close" />
      </button>
    {/if}
  </header>
  <canvas
    bind:this={canvas}
    onpointermove={onMove}
    onpointerdown={onDown}
    onpointerup={onUp}
    onpointerleave={() => (pointer = null)}
    onclick={onClick}
    onwheel={onWheel}
  ></canvas>
  {#if !loading && entries.length === 0}
    <p class="empty">{t('galaxy.empty')}</p>
  {/if}
  {#if focus}
    <aside class="focus" aria-label={focus.item.title}>
      <span class={['tile', focus.item.kind]}>
        {#if !demo}<img src={api.thumbUrl(focus.item)} alt="" />{:else}<Icon name={focus.item.kind} size={48} />{/if}
      </span>
      <h2>{focus.item.title}</h2>
      <ItemDetails item={focus.item} />
      <div class="actions">
        <button class="btn icon" type="button" disabled={demo} aria-label={t('galaxy.open')} title={t('galaxy.open')} onclick={openFocused}>
          <Icon name="search" />
        </button>
        <button class="btn" type="button" onclick={() => (focus = null)}>{t('galaxy.back')}</button>
      </div>
    </aside>
  {/if}
  {#each cards as card (card.entry.item.id)}
    <div
      class="tip"
      style:left={`${tipLeft(card.x)}px`}
      style:top={`${tipTop(card.y)}px`}
      style:opacity={Math.min(1, card.s * 1.4)}
      style:transform={`scale(${card.s})`}
      style:transform-origin={`${card.x - tipLeft(card.x)}px ${card.y - tipTop(card.y)}px`}
    >
      <span class={['tile', card.entry.item.kind]}>
        {#if !demo}<img src={api.thumbUrl(card.entry.item)} alt="" />{:else}<Icon name={card.entry.item.kind} size={30} />{/if}
      </span>
      <span class="label">{card.entry.item.title}</span>
      <span class="kind">{card.entry.item.kind} · {formatSize(card.entry.item.size)}</span>
    </div>
  {/each}
</div>

<style>
  .galaxy {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    color: var(--text);
    outline: none;
  }
  header {
    position: absolute;
    top: 4px;
    left: 0;
    right: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 16px;
    height: 40px;
    padding: 0 8px 0 12px;
    pointer-events: none;
  }
  header button {
    pointer-events: auto;
  }
  .title {
    font-weight: 600;
  }
  .hint {
    margin-left: auto;
    font-size: 12px;
    color: var(--text-3);
  }
  canvas {
    flex: 1;
    min-height: 0;
    width: 100%;
    cursor: grab;
    touch-action: none;
  }
  canvas:active {
    cursor: grabbing;
  }
  .empty {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
    color: var(--text-3);
  }
  .focus {
    position: absolute;
    top: 52px;
    right: 12px;
    bottom: 12px;
    width: 276px;
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    overflow: auto;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    animation: focus-in var(--m-view) ease-out;
  }
  .focus h2 {
    margin: 0;
    font-size: 15px;
    overflow-wrap: anywhere;
  }
  .focus .tile {
    height: 180px;
    flex: none;
  }
  .actions {
    display: flex;
    gap: 8px;
    margin-top: auto;
  }
  @keyframes focus-in {
    from {
      opacity: 0;
      transform: translateX(12px);
    }
  }
  .tip {
    position: absolute;
    width: 200px;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    pointer-events: none;
  }
  .tile {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 110px;
    border-radius: var(--radius-s);
    overflow: hidden;
    background: var(--surface-3);
    color: var(--text-2);
  }
  .tile img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .label {
    font-size: 13px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .kind {
    font-size: 12px;
    color: var(--text-3);
  }
</style>
