<script lang="ts">
  /**
   * A song drawn four ways, chosen with the button of the bar: bars, the whole waveform, the spectrogram, and
   * bars that dance with what is playing now. The first three come from numbers the media worker made once;
   * the live one reads the player's own output. Clicking or dragging jumps in the song (not on the live view).
   * Colours come from the theme, read each time it draws, so the fade between themes is followed.
   */
  import { downsample, liveBars, pseudoPeaks, shareAt } from '../lib/audio-visual';
  import type { AudioInfo } from '../lib/api/types';
  import type { AudioView } from '../lib/state/settings.svelte';
  import { t } from '../lib/i18n/index.svelte';

  let {
    view,
    info,
    seedKey,
    time,
    length,
    player,
    playing,
    onseek,
    onscrub,
  }: {
    view: AudioView;
    info: AudioInfo | null;
    /** Makes the stand-in waveform of a song that could not be decoded. */
    seedKey: string;
    time: number;
    length: number;
    player: HTMLAudioElement | undefined;
    playing: boolean;
    onseek: (seconds: number) => void;
    onscrub: (on: boolean) => void;
  } = $props();

  let canvas = $state<HTMLCanvasElement>();
  let box = $state<HTMLDivElement>();
  let rest = $state<HTMLSpanElement>();
  let done = $state<HTMLSpanElement>();
  let width = $state(0);
  let height = $state(0);
  let dragging = false;

  const peaks = $derived(info && info.peaks.length > 0 ? info.peaks : pseudoPeaks(seedKey));
  const spectrogram = $derived(info?.spectrogram ?? null);

  // --- the live view: the player's output, through an analyser -------------------------------------------------
  let context: AudioContext | undefined;
  const analysers = new WeakMap<HTMLMediaElement, AnalyserNode>();

  function analyserOf(el: HTMLAudioElement): AnalyserNode | undefined {
    const found = analysers.get(el);
    if (found) return found;
    try {
      context ??= new AudioContext();
      const analyser = context.createAnalyser();
      analyser.fftSize = 512;
      analyser.smoothingTimeConstant = 0.78;
      // From here the sound goes through the graph: it must be connected to the speakers and running, or it is silent.
      context.createMediaElementSource(el).connect(analyser);
      analyser.connect(context.destination);
      void context.resume();
      analysers.set(el, analyser);
      return analyser;
    } catch {
      return undefined;
    }
  }

  // --- drawing ----------------------------------------------------------------------------------------------------
  let spectrumCanvas: HTMLCanvasElement | undefined;
  let spectrumKey = '';
  let frame = 0;
  const smooth: number[] = [];

  function colours(): { rest: string; done: string } {
    return { rest: rest ? getComputedStyle(rest).color : '#666', done: done ? getComputedStyle(done).color : '#99f' };
  }

  function drawBars(ctx: CanvasRenderingContext2D, w: number, h: number, c: { rest: string; done: string }, share: number, dpr: number): void {
    const bar = 4 * dpr;
    const gap = 3 * dpr;
    const count = Math.max(8, Math.floor((w + gap) / (bar + gap)));
    const values = downsample(peaks, count);
    values.forEach((v, i) => {
      const bh = Math.max(3 * dpr, (v / 255) * h * 0.86);
      ctx.fillStyle = (i + 0.5) / count <= share ? c.done : c.rest;
      ctx.beginPath();
      ctx.roundRect(i * (bar + gap), (h - bh) / 2, bar, bh, bar / 2);
      ctx.fill();
    });
  }

  function drawWave(ctx: CanvasRenderingContext2D, w: number, h: number, c: { rest: string; done: string }, share: number, dpr: number): void {
    const column = 2 * dpr;
    const count = Math.max(8, Math.floor(w / column));
    const values = downsample(peaks, count);
    values.forEach((v, i) => {
      const bh = Math.max(dpr, (v / 255) * h * 0.92);
      ctx.fillStyle = (i + 0.5) / count <= share ? c.done : c.rest;
      ctx.fillRect(i * column, (h - bh) / 2, column - dpr * 0.5, bh);
    });
    // The playhead.
    ctx.fillStyle = c.done;
    ctx.fillRect(Math.min(w - dpr, share * w), 0, dpr, h);
  }

  function drawSpectrum(ctx: CanvasRenderingContext2D, w: number, h: number, c: { rest: string; done: string }, share: number, dpr: number): void {
    const data = spectrogram;
    if (!data) return;
    // Drawn once for these numbers and this colour, then only scaled.
    const key = `${data.cols}x${data.bands}:${data.data.length}:${c.done}:${seedKey}`;
    if (!spectrumCanvas || spectrumKey !== key) {
      spectrumCanvas = document.createElement('canvas');
      spectrumCanvas.width = data.cols;
      spectrumCanvas.height = data.bands;
      const s = spectrumCanvas.getContext('2d');
      if (!s) return;
      s.fillStyle = c.done;
      for (let col = 0; col < data.cols; col++) {
        for (let band = 0; band < data.bands; band++) {
          const v = (data.data[col * data.bands + band] ?? 0) / 255;
          if (v < 0.04) continue;
          s.globalAlpha = Math.min(1, v * v * 1.3 + 0.05);
          s.fillRect(col, data.bands - 1 - band, 1, 1);
        }
      }
      spectrumKey = key;
    }
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = 'high';
    ctx.drawImage(spectrumCanvas, 0, 0, w, h);
    ctx.fillStyle = c.done;
    ctx.globalAlpha = 0.9;
    ctx.fillRect(Math.min(w - dpr, share * w), 0, dpr * 1.5, h);
    ctx.globalAlpha = 1;
  }

  function drawLive(ctx: CanvasRenderingContext2D, w: number, h: number, c: { rest: string; done: string }, dpr: number): void {
    const analyser = player ? analyserOf(player) : undefined;
    const bins = new Uint8Array(analyser?.frequencyBinCount ?? 256);
    analyser?.getByteFrequencyData(bins);
    const bar = 6 * dpr;
    const gap = 4 * dpr;
    const count = Math.max(8, Math.floor((w + gap) / (bar + gap)));
    const values = liveBars(bins, count);
    values.forEach((v, i) => {
      // Rises at once, falls slowly, like a level meter.
      smooth[i] = Math.max(v, (smooth[i] ?? 0) - 9);
      const bh = Math.max(3 * dpr, ((smooth[i] ?? 0) / 255) * h * 0.92);
      ctx.fillStyle = c.done;
      ctx.globalAlpha = 0.45 + 0.55 * ((smooth[i] ?? 0) / 255);
      ctx.beginPath();
      ctx.roundRect(i * (bar + gap), h - bh, bar, bh, bar / 2);
      ctx.fill();
    });
    ctx.globalAlpha = 1;
  }

  function draw(): void {
    frame = 0;
    if (!canvas || width < 2 || height < 2) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const dpr = window.devicePixelRatio || 1;
    const w = Math.round(width * dpr);
    const h = Math.round(height * dpr);
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    ctx.clearRect(0, 0, w, h);
    const share = length > 0 ? Math.min(1, time / length) : 0;
    const c = colours();
    if (view === 'bars') drawBars(ctx, w, h, c, share, dpr);
    else if (view === 'wave') drawWave(ctx, w, h, c, share, dpr);
    else if (view === 'spectrum') drawSpectrum(ctx, w, h, c, share, dpr);
    else drawLive(ctx, w, h, c, dpr);
    // The live view keeps going while it plays, and for a moment after, so the bars can settle.
    if (view === 'live' && (playing || smooth.some((v) => v > 1))) frame = requestAnimationFrame(draw);
  }

  function schedule(): void {
    if (!frame) frame = requestAnimationFrame(draw);
  }

  // Redraw when anything it shows changes.
  $effect(() => {
    void [view, peaks, spectrogram, time, length, width, height, playing];
    schedule();
  });
  $effect(() => () => cancelAnimationFrame(frame));

  $effect(() => {
    const el = box;
    if (!el) return;
    const observer = new ResizeObserver(([entry]) => {
      width = entry?.contentRect.width ?? 0;
      height = entry?.contentRect.height ?? 0;
    });
    observer.observe(el);
    return () => observer.disconnect();
  });

  // --- pointer ------------------------------------------------------------------------------------------------------
  function seekAt(event: PointerEvent): void {
    if (!canvas || length <= 0) return;
    onseek(shareAt(event.clientX - canvas.getBoundingClientRect().left, canvas.clientWidth) * length);
  }

  function down(event: PointerEvent): void {
    if (view === 'live' || event.button !== 0) return;
    dragging = true;
    canvas?.setPointerCapture(event.pointerId);
    onscrub(true);
    seekAt(event);
  }

  function up(): void {
    if (!dragging) return;
    dragging = false;
    onscrub(false);
  }
</script>

<div bind:this={box} class="visual" role="img" aria-label={t(`audio.view.${view}`)}>
  <!-- Two hidden swatches: the theme's colours as the browser resolves them, for the canvas. -->
  <span bind:this={rest} class="swatch rest"></span>
  <span bind:this={done} class="swatch done"></span>
  {#if view === 'spectrum' && !spectrogram}
    <p class="none">{t('audio.noSpectrum')}</p>
  {/if}
  <canvas
    bind:this={canvas}
    class={{ seekable: view !== 'live' }}
    aria-hidden="true"
    onpointerdown={down}
    onpointermove={(e) => dragging && seekAt(e)}
    onpointerup={up}
    onpointercancel={up}
  ></canvas>
</div>

<style>
  .visual {
    position: relative;
    flex: 1;
    min-width: 0;
    height: 100%;
  }
  canvas {
    display: block;
    width: 100%;
    height: 100%;
    touch-action: none;
  }
  canvas.seekable {
    cursor: pointer;
  }
  .swatch {
    position: absolute;
    width: 0;
    height: 0;
    visibility: hidden;
  }
  .rest {
    color: color-mix(in oklch, var(--accent) 22%, #596074);
  }
  .done {
    color: color-mix(in oklch, var(--accent) 60%, white);
  }
  .none {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    margin: 0;
    padding: 0 24px;
    text-align: center;
    color: rgb(255 255 255 / 0.6);
  }
</style>
