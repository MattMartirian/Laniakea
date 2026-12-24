<script lang="ts">
  /**
   * A song drawn several ways, chosen with the button of the bar: the whole waveform, the spectrogram, the real
   * waveform, and live views that dance with what is playing now. The first ones come from numbers the media worker
   * made once; the live ones read the player's own output. Clicking or dragging jumps in the song (not on the live view).
   * Colours come from the theme, read each time it draws, so the fade between themes is followed.
   */
  import { graphOf } from '../lib/audio-graph';
  import { SCOPE_SIZE, bandExcursions } from '../lib/band-wave';
  import {
    BAND_CEIL_DB,
    BAND_FLOOR_DB,
    bandBins,
    bandLevels,
    colourRamp,
    dbShare,
    downsample,
    formatClock,
    formatHz,
    frequencyTicks,
    freqPosition,
    holdPeaks,
    ZOOM_SECONDS,
    scrubbedTime,
    waveRange,
    zoomStart,
    pseudoPeaks,
    shareAt,
    timeTicks,
    } from '../lib/audio-visual';
  import type { AudioInfo } from '../lib/api/types';
  import { AUDIO_VIEWS, type AudioView } from '../lib/state/settings.svelte';
  import { motion } from '../lib/motion/index.svelte';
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
  let swatches = $state<Record<'s0' | 's1' | 's2' | 's3' | 's4', HTMLSpanElement | undefined>>({ s0: undefined, s1: undefined, s2: undefined, s3: undefined, s4: undefined });
  let width = $state(0);
  let height = $state(0);
  let dragging = false;

  const isLive = $derived(view === 'live' || view === 'liveWave' || view === 'bands');
  const peaks = $derived(info && info.peaks.length > 0 ? info.peaks : pseudoPeaks(seedKey));
  const spectrogram = $derived(info?.spectrogram ?? null);

  // --- the live views: the player's output, through the shared audio graph (see audio-graph.ts) -------------------
  /**
   * How smooth the live wave is, in one place. `attack` is how much of the way to a higher value it covers each
   * frame (1 is at once), `fall` how much a bar drops per frame, and `blur` how much of each bar is borrowed from
   * its two neighbours. Raise `attack` and lower `fall` and `blur` for a livelier picture.
   */
  const LIVE_SMOOTHING = { attack: 0.28, fall: 0.011, blur: 0.25 };
  const LIVE_FLOOR_DB = -85;
  const LIVE_CEIL_DB = -12;
  /** A paused song is silent for the drawing: the bars fall to nothing instead of freezing on the last sound. */
  const paused = $derived(!playing);
  const analyserOf = (el: HTMLAudioElement): AnalyserNode | undefined => graphOf(el)?.analyser;

  // --- drawing ----------------------------------------------------------------------------------------------------
  let spectrumCanvas: HTMLCanvasElement | undefined;
  let spectrumKey = '';
  let frame = 0;
  const smooth: number[] = [];
  const smoothUp: number[] = [];
  const smoothDown: number[] = [];
  /** The band view's levels and caps, kept between frames so they move smoothly;. */
  let bandCaps: number[] = [];
  let bandSmooth: number[] = [];

  function colours(): { rest: string; done: string } {
    return { rest: rest ? getComputedStyle(rest).color : '#666', done: done ? getComputedStyle(done).color : '#99f' };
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

  // The spectrogram has labels around it, so it draws inside a plot area; clicks map onto that area too.
  const GUTTER = { left: 40, bottom: 18, right: 48, top: 8 };

  function plotShare(x: number): number {
    return shareAt(x - GUTTER.left, width - GUTTER.left - GUTTER.right);
  }

  /** The colour a CSS colour really is, as [r, g, b]: a canvas turns any CSS colour into pixels. */
  function rgbOf(css: string): [number, number, number] {
    const probe = document.createElement('canvas');
    probe.width = probe.height = 1;
    const p = probe.getContext('2d', { willReadFrequently: true });
    if (!p) return [128, 128, 160];
    p.fillStyle = css;
    p.fillRect(0, 0, 1, 1);
    const [r = 0, g = 0, b = 0] = p.getImageData(0, 0, 1, 1).data;
    return [r, g, b];
  }

  let ramp: [number, number, number][] = [];
  let rampKey = '';

  /** 256 colours from the theme: dark, then the accent, then bright, so loud parts glow and quiet ones sink into the page. */
  function themeRamp(): [number, number, number][] {
    const names = ['s0', 's1', 's2', 's3', 's4'] as const;
    const css = names.map((n) => (swatches[n] ? getComputedStyle(swatches[n]).color : '#000'));
    const key = css.join('|');
    if (key !== rampKey) {
      ramp = colourRamp(css.map(rgbOf), 256);
      rampKey = key;
    }
    return ramp;
  }

  function drawSpectrum(ctx: CanvasRenderingContext2D, w: number, h: number, c: { rest: string; done: string }, share: number, dpr: number): void {
    const data = spectrogram;
    if (!data) return;
    const colours = themeRamp();
    const x0 = GUTTER.left * dpr;
    const y0 = GUTTER.top * dpr;
    const pw = w - x0 - GUTTER.right * dpr;
    const ph = h - y0 - GUTTER.bottom * dpr;
    if (pw < 20 || ph < 20) return;

    // The picture itself, one pixel per value, drawn once for these numbers and this theme, then only scaled.
    const key = `${data.cols}x${data.bands}:${data.data.length}:${rampKey}:${seedKey}`;
    if (!spectrumCanvas || spectrumKey !== key) {
      spectrumCanvas = document.createElement('canvas');
      spectrumCanvas.width = data.cols;
      spectrumCanvas.height = data.bands;
      const s = spectrumCanvas.getContext('2d');
      if (!s) return;
      const image = s.createImageData(data.cols, data.bands);
      for (let col = 0; col < data.cols; col++) {
        for (let band = 0; band < data.bands; band++) {
          const v = data.data[col * data.bands + band] ?? 0;
          const [r, g, b] = colours[v] ?? [0, 0, 0];
          const at = ((data.bands - 1 - band) * data.cols + col) * 4;
          image.data[at] = r;
          image.data[at + 1] = g;
          image.data[at + 2] = b;
          image.data[at + 3] = 255;
        }
      }
      s.putImageData(image, 0, 0);
      spectrumKey = key;
    }
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = 'high';
    ctx.drawImage(spectrumCanvas, x0, y0, pw, ph);

    ctx.font = `${11 * dpr}px system-ui, sans-serif`;
    ctx.fillStyle = c.rest;
    ctx.strokeStyle = 'rgb(255 255 255 / 0.14)';
    ctx.lineWidth = dpr;
    // Frequency axis, log scale.
    ctx.textAlign = 'right';
    ctx.textBaseline = 'middle';
    for (const tick of frequencyTicks(data.minHz, data.maxHz)) {
      const y = y0 + ph * (1 - tick.at);
      ctx.beginPath();
      ctx.moveTo(x0, y);
      ctx.lineTo(x0 + pw, y);
      ctx.stroke();
      ctx.fillText(formatHz(tick.hz), x0 - 6 * dpr, y);
    }
    // Time axis.
    ctx.textAlign = 'center';
    ctx.textBaseline = 'top';
    for (const second of timeTicks(length, pw / dpr)) {
      const x = x0 + (second / length) * pw;
      ctx.beginPath();
      ctx.moveTo(x, y0 + ph);
      ctx.lineTo(x, y0 + ph + 3 * dpr);
      ctx.stroke();
      ctx.fillText(formatClock(second), Math.min(w - 14 * dpr, Math.max(x0 + 8 * dpr, x)), y0 + ph + 4 * dpr);
    }
    // Level scale: the colours from the loudest (top) to the quietest, with their dB.
    const bx = x0 + pw + 10 * dpr;
    const bw = 10 * dpr;
    for (let i = 0; i < ph; i++) {
      const [r, g, b] = colours[Math.round(255 * (1 - i / (ph - 1)))] ?? [0, 0, 0];
      ctx.fillStyle = `rgb(${r} ${g} ${b})`;
      ctx.fillRect(bx, y0 + i, bw, 1);
    }
    ctx.fillStyle = c.rest;
    ctx.textAlign = 'left';
    ctx.textBaseline = 'top';
    ctx.fillText(`${data.ceilDb}`, bx + bw + 4 * dpr, y0);
    ctx.textBaseline = 'bottom';
    ctx.fillText(`${data.floorDb}`, bx + bw + 4 * dpr, y0 + ph);
    ctx.textBaseline = 'middle';
    ctx.fillText('dB', bx + bw + 4 * dpr, y0 + ph / 2);
    // The playhead.
    ctx.fillStyle = c.done;
    ctx.fillRect(x0 + Math.min(pw - dpr, share * pw), y0, dpr * 1.5, ph);
  }

  /**
   * The live bars: one row of fixed frequency bands, bass on the left to treble on the right, every bar growing
   * up from one baseline. Each frame every bar takes the height of the sound its own band has right now, so they
   * all move at once; nothing is written over time and there is no copy of anything. A bar rests at a small
   * height when nothing sounds.
   */
  function drawLive(ctx: CanvasRenderingContext2D, w: number, h: number, c: { rest: string; done: string }, dpr: number): void {
    const analyser = player ? analyserOf(player) : undefined;
    const db = new Float32Array(analyser?.frequencyBinCount ?? 4096).fill(-Infinity);
    if (!paused) analyser?.getFloatFrequencyData(db);
    const rate = analyser?.context.sampleRate ?? 44100;
    const bar = 6 * dpr;
    const gap = 4 * dpr;
    const count = Math.max(8, Math.floor((w + gap) / (bar + gap)));
    const MIN = 40;
    const MAX = 14000;
    const levels = bandLevels(db, bandBins(count, MIN, MAX, rate, db.length)).map((v, i) => {
      // Music falls about 3 dB per octave towards the treble; adding it back makes the bars level, so the
      // shape shows what is loud in each band and not just that the bass is always louder.
      const hz = MIN * (MAX / MIN) ** ((i + 0.5) / count);
      return dbShare(v + 3 * Math.log2(hz / 1000), LIVE_FLOOR_DB, LIVE_CEIL_DB);
    });
    const left = (w - (count * (bar + gap) - gap)) / 2;
    levels.forEach((v, i) => {
      // Rises at once and falls at a steady speed, like a level meter.
      smooth[i] = Math.max(v, (smooth[i] ?? 0) - 0.03);
      const s = smooth[i] ?? 0;
      const bh = Math.max(3 * dpr, s * h * 0.92);
      ctx.fillStyle = c.done;
      ctx.globalAlpha = 0.4 + 0.6 * s;
      ctx.beginPath();
      ctx.roundRect(left + i * (bar + gap), h - bh, bar, bh, bar / 2);
      ctx.fill();
    });
    ctx.globalAlpha = 1;
  }

  /**
   * The live wave: the same fixed bands, bass on the left to treble on the right, but each bar grows from the
   * middle line by two lengths of its own: how far the band's signal reaches above zero and how far below it,
   * measured separately from the real samples (see band-wave.ts). A symmetric sound gives equal halves, and a
   * real one, with kicks, distortion or an offset, gives halves of different size. Nothing is kept except the
   * fall of each half, and a bar rests at a small height when nothing sounds.
   */
  function drawLiveWave(ctx: CanvasRenderingContext2D, w: number, h: number, c: { rest: string; done: string }, dpr: number): void {
    const analyser = player ? analyserOf(player) : undefined;
    const samples = new Float32Array(analyser?.fftSize ?? SCOPE_SIZE);
    if (!paused) analyser?.getFloatTimeDomainData(samples);
    const rate = analyser?.context.sampleRate ?? 44100;
    const bar = 6 * dpr;
    const gap = 4 * dpr;
    const count = Math.max(8, Math.floor((w + gap) / (bar + gap)));
    const MIN = 40;
    const MAX = 14000;
    const { up, down } = bandExcursions(samples, bandBins(count, MIN, MAX, rate, SCOPE_SIZE / 2));
    // Amplitude to a share of the height: -70 dB is nothing and -4 dB is the top. The treble tilt is added back
    // as in the other live view, so the bars show what is loud in each band.
    const share = (amplitude: number, i: number): number => {
      const hz = MIN * (MAX / MIN) ** ((i + 0.5) / count);
      return dbShare(20 * Math.log10(Math.max(amplitude, 1e-5)) + 3 * Math.log2(hz / 1000), -70, -4);
    };
    const left = (w - (count * (bar + gap) - gap)) / 2;
    const mid = h / 2;
    const { attack, fall, blur } = LIVE_SMOOTHING;
    const rawUp = Array.from({ length: count }, (_, i) => share(up[i] ?? 0, i));
    const rawDown = Array.from({ length: count }, (_, i) => share(down[i] ?? 0, i));
    // A little of each neighbour, so one band that spikes on its own does not look like static.
    const mix = (v: number[], i: number): number => (v[i] ?? 0) * (1 - 2 * blur) + (v[i - 1] ?? v[i] ?? 0) * blur + (v[i + 1] ?? v[i] ?? 0) * blur;
    const ease = (prev: number, target: number): number => (target > prev ? prev + (target - prev) * attack : Math.max(target, prev - fall));
    for (let i = 0; i < count; i++) {
      smoothUp[i] = ease(smoothUp[i] ?? 0, mix(rawUp, i));
      smoothDown[i] = ease(smoothDown[i] ?? 0, mix(rawDown, i));
      const u = smoothUp[i] ?? 0;
      const d = smoothDown[i] ?? 0;
      const above = Math.max(1.5 * dpr, u * (mid - 3 * dpr));
      const below = Math.max(1.5 * dpr, d * (mid - 3 * dpr));
      ctx.fillStyle = c.done;
      ctx.globalAlpha = 0.4 + 0.6 * Math.max(u, d);
      ctx.beginPath();
      ctx.roundRect(left + i * (bar + gap), mid - above, bar, above + below, bar / 2);
      ctx.fill();
    }
    ctx.globalAlpha = 1;
  }

  /**
   * The real waveform in two parts. Above, a close-up of ZOOM_SECONDS of the song with the playing moment fixed
   * in the middle: the wave moves past it, the part already played in one colour and the part to come in the
   * other, each column showing the song's real lowest and highest sample. Below, the whole song small, with a
   * marker at the position. Both are scaled in the worker so the loudest sample of the song is full height.
   */
  function drawRealWave(ctx: CanvasRenderingContext2D, w: number, h: number, c: { rest: string; done: string }, dpr: number): void {
    const wave = info?.waveform;
    if (!wave || length <= 0) return;
    const now = playing && player ? player.currentTime : time;
    // The overview below is a thin strip (about a tenth of the height); the zoomed wave takes the rest.
    const topH = Math.round(h * 0.88);
    const mid = topH / 2;
    const reach = mid - 4 * dpr;
    const column = 2 * dpr;
    const columns = Math.ceil(w / column);
    const start = zoomStart(now);
    ctx.fillStyle = c.rest;
    ctx.globalAlpha = 0.3;
    ctx.fillRect(0, mid - dpr / 2, w, dpr);
    ctx.globalAlpha = 1;
    for (let i = 0; i < columns; i++) {
      const t0 = start + (i / columns) * ZOOM_SECONDS;
      const t1 = start + ((i + 1) / columns) * ZOOM_SECONDS;
      const r = waveRange(wave.fine, t0 / length, t1 / length);
      if (!r) continue;
      ctx.fillStyle = (t0 + t1) / 2 <= now ? c.done : c.rest;
      const top = mid - r.high * reach;
      const bottom = mid - r.low * reach;
      ctx.fillRect(i * column, top, column - dpr * 0.5, Math.max(dpr, bottom - top));
    }
    // The fixed playhead in the middle.
    ctx.fillStyle = c.done;
    ctx.globalAlpha = 0.9;
    ctx.fillRect(w / 2 - dpr, 0, 2 * dpr, topH);
    ctx.globalAlpha = 1;

    // The whole song, small, below.
    const overviewTop = topH + 8 * dpr;
    const overviewH = Math.min(h - overviewTop, Math.round(h * 0.11));
    if (overviewH < 8 * dpr) return;
    const omid = overviewTop + overviewH / 2;
    const oreach = overviewH / 2 - dpr;
    const share = Math.min(1, Math.max(0, now / length));
    const ocolumns = Math.ceil(w / column);
    for (let i = 0; i < ocolumns; i++) {
      const r = waveRange(wave.coarse, i / ocolumns, (i + 1) / ocolumns);
      if (!r) continue;
      ctx.fillStyle = (i + 0.5) / ocolumns <= share ? c.done : c.rest;
      const top = omid - r.high * oreach;
      const bottom = omid - r.low * oreach;
      ctx.fillRect(i * column, top, column - dpr * 0.5, Math.max(dpr, bottom - top));
    }
    ctx.fillStyle = c.done;
    ctx.fillRect(Math.min(w - 2 * dpr, share * w), overviewTop, 2 * dpr, overviewH);
  }

  function drawBands(ctx: CanvasRenderingContext2D, w: number, h: number, c: { rest: string; done: string }, dpr: number): void {
    const analyser = player ? analyserOf(player) : undefined;
    const db = new Float32Array(analyser?.frequencyBinCount ?? 4096).fill(-Infinity);
    analyser?.getFloatFrequencyData(db);
    const rate = analyser?.context.sampleRate ?? 44100;
    const x0 = 38 * dpr;
    const y0 = 6 * dpr;
    const pw = w - x0 - 6 * dpr;
    const ph = h - y0 - 20 * dpr;
    if (pw < 40 || ph < 20) return;
    const MIN_HZ = 20;
    const MAX_HZ = 20000;
    const count = Math.max(12, Math.min(64, Math.floor(pw / (9 * dpr))));
    const bins = bandBins(count, MIN_HZ, MAX_HZ, rate, db.length);
    const levels = bandLevels(db, bins).map((v) => (Number.isFinite(v) ? v : BAND_FLOOR_DB));
    // The bars rise at once and fall at a steady speed; the caps hold longer.
    bandSmooth = levels.map((v, i) => Math.max(v, (bandSmooth[i] ?? BAND_FLOOR_DB) - 1.2));
    bandCaps = holdPeaks(bandCaps, bandSmooth, 0.35);

    ctx.font = `${11 * dpr}px system-ui, sans-serif`;
    ctx.lineWidth = dpr;
    ctx.strokeStyle = 'rgb(255 255 255 / 0.12)';
    ctx.fillStyle = c.rest;
    ctx.textAlign = 'right';
    ctx.textBaseline = 'middle';
    for (let level = BAND_CEIL_DB; level >= BAND_FLOOR_DB + 10; level -= 20) {
      const y = y0 + ph * (1 - dbShare(level));
      ctx.beginPath();
      ctx.moveTo(x0, y);
      ctx.lineTo(x0 + pw, y);
      ctx.stroke();
      ctx.fillText(`${level}`, x0 - 6 * dpr, y);
    }
    ctx.textAlign = 'center';
    ctx.textBaseline = 'top';
    for (const tick of frequencyTicks(MIN_HZ, MAX_HZ, 0.09)) {
      const x = x0 + pw * freqPosition(tick.hz, MIN_HZ, MAX_HZ);
      ctx.beginPath();
      ctx.moveTo(x, y0 + ph);
      ctx.lineTo(x, y0 + ph + 3 * dpr);
      ctx.stroke();
      ctx.fillText(formatHz(tick.hz), Math.min(w - 10 * dpr, Math.max(x0 + 6 * dpr, x)), y0 + ph + 5 * dpr);
    }
    const slot = pw / count;
    const gap = Math.max(dpr, slot * 0.18);
    const gradient = ctx.createLinearGradient(0, y0 + ph, 0, y0);
    gradient.addColorStop(0, c.rest);
    gradient.addColorStop(1, c.done);
    bandSmooth.forEach((v, i) => {
      const bh = ph * dbShare(v);
      ctx.fillStyle = gradient;
      ctx.fillRect(x0 + i * slot + gap / 2, y0 + ph - bh, slot - gap, Math.max(0, bh));
      const cap = y0 + ph * (1 - dbShare(bandCaps[i] ?? BAND_FLOOR_DB));
      ctx.fillStyle = c.done;
      ctx.fillRect(x0 + i * slot + gap / 2, cap - 2 * dpr, slot - gap, 2 * dpr);
    });
    ctx.textAlign = 'left';
    ctx.textBaseline = 'top';
    ctx.fillStyle = c.rest;
    ctx.fillText('dB', 4 * dpr, 0);
  }

  /** The view that was last drawn, so a change of view can be told apart from a plain redraw. */
  let drawnView: AudioView | null = null;
  const SLIDE = 36;

  /**
   * Changing view is a short carousel: the old picture, kept as it was, slides a little out and fades while the
   * new one slides in and fades in, towards the side the new view is on in the list. Reduced motion keeps only the
   * fade, and no motion at all skips it.
   */
  function transitionView(from: AudioView, to: AudioView): void {
    const target = canvas;
    const duration = motion.duration('view');
    if (!target || duration <= 0 || target.width < 2) return;
    const dir = Math.sign(AUDIO_VIEWS.indexOf(to) - AUDIO_VIEWS.indexOf(from)) || 1;
    const move = motion.allowsMovement ? SLIDE : 0;
    const ghost = document.createElement('canvas');
    ghost.width = target.width;
    ghost.height = target.height;
    ghost.getContext('2d')?.drawImage(target, 0, 0);
    ghost.className = 'ghost';
    ghost.setAttribute('aria-hidden', 'true');
    target.after(ghost);
    const options = { duration, easing: 'cubic-bezier(0.3, 0.8, 0.3, 1)', fill: 'both' } as const;
    ghost
      .animate([{ opacity: 1, transform: 'translateX(0)' }, { opacity: 0, transform: `translateX(${-dir * move}px)` }], options)
      .finished.then(() => ghost.remove(), () => ghost.remove());
    target.animate([{ opacity: 0, transform: `translateX(${dir * move}px)` }, { opacity: 1, transform: 'translateX(0)' }], options);
  }

  function draw(): void {
    frame = 0;
    if (!canvas || width < 2 || height < 2) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    if (drawnView !== null && drawnView !== view) transitionView(drawnView, view);
    drawnView = view;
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
    if (view === 'wave') drawWave(ctx, w, h, c, share, dpr);
    else if (view === 'spectrum') drawSpectrum(ctx, w, h, c, share, dpr);
    else if (view === 'live') drawLive(ctx, w, h, c, dpr);
    else if (view === 'liveWave') drawLiveWave(ctx, w, h, c, dpr);
    else if (view === 'realWave') drawRealWave(ctx, w, h, c, dpr);
    else drawBands(ctx, w, h, c, dpr);
    // The live views keep going while it plays, and for a moment after, so the bars can settle.
    const moving = playing || smooth.some((v) => v > 0.01) || smoothUp.some((v) => v > 0.01) || smoothDown.some((v) => v > 0.01) || bandSmooth.some((v, i) => v > BAND_FLOOR_DB + 1 || (bandCaps[i] ?? BAND_FLOOR_DB) > BAND_FLOOR_DB + 1);
    if (((view === 'live' || view === 'liveWave' || view === 'bands') && moving) || (view === 'realWave' && playing)) frame = requestAnimationFrame(draw);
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
  /** In the real waveform, dragging the close-up moves the song under the fixed playhead; the small one seeks. */
  let zoomDrag: { x: number; time: number } | null = null;

  function seekAt(event: PointerEvent): void {
    if (!canvas || length <= 0) return;
    if (zoomDrag) {
      onseek(scrubbedTime(zoomDrag.time, event.clientX - zoomDrag.x, canvas.clientWidth, length));
      return;
    }
    const x = event.clientX - canvas.getBoundingClientRect().left;
    onseek((view === 'spectrum' ? plotShare(x) : shareAt(x, canvas.clientWidth)) * length);
  }

  function down(event: PointerEvent): void {
    if (isLive || event.button !== 0) return;
    dragging = true;
    canvas?.setPointerCapture(event.pointerId);
    zoomDrag = null;
    if (view === 'realWave' && canvas && event.clientY - canvas.getBoundingClientRect().top < canvas.clientHeight * 0.88) {
      zoomDrag = { x: event.clientX, time: playing && player ? player.currentTime : time };
    }
    onscrub(true);
    seekAt(event);
  }

  function up(): void {
    if (!dragging) return;
    dragging = false;
    zoomDrag = null;
    onscrub(false);
  }
</script>

<div bind:this={box} class="visual" role="img" aria-label={t(`audio.view.${view}`)}>
  <!-- Two hidden swatches: the theme's colours as the browser resolves them, for the canvas. -->
  <span bind:this={rest} class="swatch rest"></span>
  <span bind:this={done} class="swatch done"></span>
  <span bind:this={swatches.s0} class="swatch s0"></span>
  <span bind:this={swatches.s1} class="swatch s1"></span>
  <span bind:this={swatches.s2} class="swatch s2"></span>
  <span bind:this={swatches.s3} class="swatch s3"></span>
  <span bind:this={swatches.s4} class="swatch s4"></span>
  {#if view === 'spectrum' && !spectrogram}
    <p class="none">{t('audio.noSpectrum')}</p>
  {/if}
  {#if view === 'realWave' && !info?.waveform}
    <p class="none">{t('audio.noWave')}</p>
  {/if}
  <canvas
    bind:this={canvas}
    class={{ seekable: !isLive }}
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
  /* The picture that was on screen, sliding out over the new one while the view changes. */
  .visual :global(canvas.ghost) {
    position: absolute;
    inset: 0;
    display: block;
    width: 100%;
    height: 100%;
    pointer-events: none;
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
    color: color-mix(in oklch, var(--accent) 22%, #8a90a6);
  }
  .done {
    color: color-mix(in oklch, var(--accent) 60%, white);
  }
  .s0 {
    color: color-mix(in oklch, var(--accent) 8%, #05060a);
  }
  .s1 {
    color: color-mix(in oklch, var(--accent) 45%, #0a0c14);
  }
  .s2 {
    color: var(--accent);
  }
  .s3 {
    color: color-mix(in oklch, var(--accent) 45%, #ffe9c4);
  }
  .s4 {
    color: #fff;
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
