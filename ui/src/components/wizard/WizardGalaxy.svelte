<script lang="ts">
  /**
   * A small galaxy that fills the wizard's background: a bright core and two spiral arms of stars, turning
   * slowly, the inner ones faster. It is the same idea as the Galaxy view of the app, drawn in the colours of
   * the active theme. With full motion it turns and twinkles; with reduced motion it is drawn once and fades
   * in; with motion off it is a still picture. `intensity` (0 to 1) and `speed` ease towards their targets.
   */
  import { untrack } from 'svelte';
  import { motion } from '../../lib/motion/index.svelte';
  import { settings } from '../../lib/state/settings.svelte';

  let { intensity = 1, speed = 1 }: { intensity?: number; speed?: number } = $props();

  interface Star {
    /** Radius from the core (0 to 1) and angle at rest. */
    r: number;
    a: number;
    size: number;
    shade: number;
    phase: number;
  }

  /** A tiny seeded generator, so the galaxy is the same every time it opens. */
  function rng(seed: number): () => number {
    let s = seed >>> 0;
    return () => {
      s = (s + 0x6d2b79f5) >>> 0;
      let t = s;
      t = Math.imul(t ^ (t >>> 15), t | 1);
      t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
      return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
  }

  const stars: Star[] = (() => {
    const random = rng(20261222);
    const out: Star[] = [];
    for (let i = 0; i < 2600; i++) {
      const bulge = random() < 0.22;
      const r = bulge ? Math.pow(random(), 2.2) * 0.22 : 0.06 + Math.pow(random(), 0.8) * 0.94;
      // Two arms: the angle follows the radius, with a spread that widens outwards.
      const arm = random() < 0.5 ? 0 : Math.PI;
      const spread = (random() - 0.5) * (0.35 + r * 0.9);
      const a = bulge ? random() * Math.PI * 2 : arm + r * 5.2 + spread;
      out.push({ r, a, size: 0.6 + Math.pow(random(), 4) * 2.2, shade: Math.floor(random() * 4), phase: random() * Math.PI * 2 });
    }
    return out;
  })();

  let canvas = $state<HTMLCanvasElement>();
  let palette: string[] = ['#aeb8ff', '#d2b6ff', '#8fe6d3', '#e8eaf0'];
  let core = '#8f9dff';
  let light = false;

  /** Reads the theme's own colours, so every theme gets a galaxy of its own. */
  function readPalette(): void {
    const css = getComputedStyle(document.documentElement);
    const get = (name: string, fallback: string) => css.getPropertyValue(name).trim() || fallback;
    light = document.documentElement.dataset.scheme === 'light';
    core = get('--accent', core);
    // The accent leads, so every theme's galaxy carries its own colour; the file colours and the text colour fill in.
    palette = [core, get('--kind-image-text', palette[0]), get('--kind-note-text', palette[1]), get(light ? '--text-2' : '--text', palette[3])];
    if (light) palette = [get('--accent-strong', core), get('--kind-note', palette[1]), get('--kind-audio', palette[2]), get('--text-2', palette[3])];
  }

  $effect(() => {
    void settings.theme;
    readPalette();
  });

  // Runs again when the motion level changes, so the animation starts or stops at once.
  $effect(() => {
    void motion.level;
    const cv = canvas;
    const ctx = cv?.getContext('2d');
    if (!cv || !ctx) return;
    let width = 0;
    let height = 0;
    let frame = 0;
    let last = performance.now();
    let turn = 0;
    let shown = 0;
    let level = untrack(() => intensity);
    let pace = untrack(() => speed);
    const born = last;

    function resize(): void {
      const ratio = Math.min(window.devicePixelRatio || 1, 2);
      width = cv!.clientWidth;
      height = cv!.clientHeight;
      cv!.width = Math.round(width * ratio);
      cv!.height = Math.round(height * ratio);
      ctx!.setTransform(ratio, 0, 0, ratio, 0, 0);
      if (motion.level === 'none') draw(performance.now());
    }

    function draw(now: number): void {
      const c = ctx!;
      c.clearRect(0, 0, width, height);
      const full = motion.level === 'full';
      const radius = Math.min(width * 0.6, height * 1.1);
      const cx = width / 2;
      const cy = height / 2;
      const tilt = 0.5;
      const reveal = motion.level === 'none' ? 1 : Math.min(1, (now - born) / (motion.level === 'full' ? 2600 : 600));
      shown = 1 - Math.pow(1 - reveal, 3);
      const alpha = shown * level * (light ? 0.8 : 1);

      // The core's glow.
      const glow = c.createRadialGradient(cx, cy, 0, cx, cy, radius * 0.38);
      glow.addColorStop(0, core);
      glow.addColorStop(1, 'transparent');
      c.globalAlpha = 0.5 * alpha;
      c.fillStyle = glow;
      c.fillRect(cx - radius, cy - radius, radius * 2, radius * 2);

      for (const star of stars) {
        // The inner stars turn faster, like a real disk.
        const angle = star.a + (full ? turn / (0.35 + star.r) : 0);
        const x = cx + Math.cos(angle) * star.r * radius * shown;
        const y = cy + Math.sin(angle) * star.r * radius * shown * tilt;
        const twinkle = full ? 0.75 + 0.25 * Math.sin(now / 900 + star.phase) : 1;
        c.globalAlpha = Math.min(1, (0.45 + (1 - star.r) * 0.55) * alpha * twinkle);
        c.fillStyle = palette[star.shade];
        const s = star.size;
        if (s > 1.4) {
          c.beginPath();
          c.arc(x, y, s, 0, Math.PI * 2);
          c.fill();
        } else {
          c.fillRect(x - s / 2, y - s / 2, s, s);
        }
      }
      c.globalAlpha = 1;
    }

    function tick(now: number): void {
      const dt = Math.min(0.1, (now - last) / 1000);
      last = now;
      // Ease the targets so a change of step never jumps.
      level += (intensity - level) * Math.min(1, dt * 2.2);
      pace += (speed - pace) * Math.min(1, dt * 1.6);
      turn += dt * 0.045 * pace;
      draw(now);
      frame = requestAnimationFrame(tick);
    }

    resize();
    const observer = new ResizeObserver(resize);
    observer.observe(cv);
    if (motion.level === 'none') draw(performance.now());
    else frame = requestAnimationFrame(tick);
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
    };
  });
</script>

<canvas bind:this={canvas} aria-hidden="true"></canvas>

<style>
  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }
</style>
