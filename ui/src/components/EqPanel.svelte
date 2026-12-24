<script lang="ts">
  /**
   * The equalizer of the video or song on screen. Three modes keep their values side by side: Simple (bass,
   * mids, highs), Advanced (six fixed bands drawn as a curve with a handle each) and Pro (any bands, each with
   * its own type, frequency, gain and width). The curve is the real response of the filters being played.
   */
  import { MAX_HZ, MIN_HZ, formatBandType } from '../lib/eq-labels';
  import {
    ADVANCED_BANDS,
    BAND_TYPES,
    GAIN_LIMIT,
    HEADROOM_DB,
    MAX_PRO_BANDS,
    PRESETS,
    curve,
    defaultEq,
    filtersFor,
    newBand,
    peakBoost,
    presetOf,
    type BandType,
    type EqMode,
  } from '../lib/eq';
  import { formatHz, frequencyTicks, freqPosition } from '../lib/audio-visual';
  import { t } from '../lib/i18n/index.svelte';
  import type { Equalizer } from '../lib/state/eq.svelte';
  import Icon from './Icon.svelte';
  import Switch from './Switch.svelte';
  import Slider from './Slider.svelte';
  import Select from './Select.svelte';
  import { mFade } from '../lib/motion/transitions';
  import { motion } from '../lib/motion/index.svelte';

  let { equalizer }: { equalizer: Equalizer } = $props();

  const eq = $derived(equalizer.eq);
  const MODES: EqMode[] = ['simple', 'advanced', 'pro'];
  /** The curve is drawn in real pixels, so it takes the whole width it is given and nothing is left empty at the sides. */
  let W = $state(600);
  const H = 150;
  const specs = $derived(filtersFor(eq));
  const path = $derived(
    curve(specs, 120)
      .map((db, i) => `${i === 0 ? 'M' : 'L'}${((i / 119) * W).toFixed(1)} ${yOf(db).toFixed(1)}`)
      .join(' '),
  );
  const boost = $derived(peakBoost(eq));
  let selected = $state(0);
  /** The chosen band, kept inside the list when bands are removed or the file changes. */
  const at = $derived(Math.min(selected, eq.pro.length - 1));
  const band = $derived(eq.pro[at]);

  const yOf = (db: number): number => H / 2 - (Math.max(-GAIN_LIMIT, Math.min(GAIN_LIMIT, db)) / GAIN_LIMIT) * (H / 2 - 6);
  const gainOf = (y: number): number => Math.round(((H / 2 - y) / (H / 2 - 6)) * GAIN_LIMIT * 2) / 2;
  const xOf = (hz: number): number => freqPosition(hz, MIN_HZ, MAX_HZ) * W;
  const hzOf = (x: number): number => Math.round(MIN_HZ * (MAX_HZ / MIN_HZ) ** Math.max(0, Math.min(1, x / W)));
  const sign = (v: number): string => (v > 0 ? `+${v}` : `${v}`);

  /** The handles of the curve for the current mode: simple has none, advanced six, pro one per band. */
  const handles = $derived(
    eq.mode === 'advanced'
      ? ADVANCED_BANDS.map((b, i) => ({ freq: b.freq, gain: eq.advanced[i] ?? 0, label: formatHz(b.freq) }))
      : eq.mode === 'pro'
        ? eq.pro.map((b, i) => ({ freq: b.freq, gain: b.gain, label: String(i + 1) }))
        : [],
  );

  function setHandle(i: number, gain: number, freq?: number): void {
    equalizer.update((d) => {
      if (d.mode === 'advanced') d.advanced[i] = gain;
      else if (d.mode === 'pro' && d.pro[i]) {
        d.pro[i].gain = gain;
        if (freq !== undefined) d.pro[i].freq = freq;
      }
    });
    if (eq.mode === 'pro') selected = i;
  }

  let svg = $state<SVGSVGElement>();
  let dragging = -1;
  function point(event: PointerEvent): { x: number; y: number } {
    const box = svg!.getBoundingClientRect();
    return { x: ((event.clientX - box.left) / box.width) * W, y: ((event.clientY - box.top) / box.height) * H };
  }
  function down(event: PointerEvent, i: number): void {
    dragging = i;
    (event.currentTarget as Element).setPointerCapture(event.pointerId);
    if (eq.mode === 'pro') selected = i;
  }
  function move(event: PointerEvent): void {
    if (dragging < 0 || !svg) return;
    const p = point(event);
    setHandle(dragging, gainOf(p.y), eq.mode === 'pro' ? hzOf(p.x) : undefined);
  }
  function key(event: KeyboardEvent, i: number): void {
    const h = handles[i];
    if (!h) return;
    const step = event.shiftKey ? 3 : 0.5;
    if (event.key === 'ArrowUp') setHandle(i, h.gain + step);
    else if (event.key === 'ArrowDown') setHandle(i, h.gain - step);
    else if (eq.mode === 'pro' && event.key === 'ArrowRight') setHandle(i, h.gain, Math.round(h.freq * 1.06));
    else if (eq.mode === 'pro' && event.key === 'ArrowLeft') setHandle(i, h.gain, Math.round(h.freq / 1.06));
    else return;
    event.preventDefault();
  }

  function addBand(): void {
    if (eq.pro.length >= MAX_PRO_BANDS) return;
    equalizer.update((d) => d.pro.push(newBand(1000)));
    selected = eq.pro.length - 1;
  }
  function removeBand(): void {
    if (eq.pro.length <= 1) return;
    const gone = at;
    equalizer.update((d) => d.pro.splice(gone, 1));
    selected = Math.max(0, gone - 1);
  }
  const bandNames = ['eq.bass', 'eq.mids', 'eq.highs'] as const;

  // Changing mode: the highlight slides to the new tab, the old page fades out and the new one in, and the panel
  // takes the height of the new page smoothly.
  let tabs = $state<HTMLDivElement>();
  let pillX = $state(0);
  let pillW = $state(0);
  let pillReady = $state(false);
  $effect(() => {
    void eq.mode;
    const on = tabs?.querySelector<HTMLElement>('[aria-checked="true"]');
    if (!on) return;
    pillX = on.offsetLeft;
    pillW = on.offsetWidth;
    // The first placement is instant; only later ones glide.
    requestAnimationFrame(() => (pillReady = true));
  });

  let pageH = $state(0);
  const stageH = $derived(pageH > 0 ? pageH : null);
  /** The page leaving drops out of the flow so the panel can already grow or shrink to the new page. */
  function fadeOut(node: Element) {
    const el = node as HTMLElement;
    el.style.position = 'absolute';
    el.style.inset = '0 0 auto 0';
    return mFade(node);
  }
  function fadeIn(node: Element) {
    const base = mFade(node);
    return { ...base, delay: motion.allowsMovement ? (base.duration ?? 0) * 0.5 : 0 };
  }
</script>

<section class="eq" aria-label={t('eq.title')}>
  <div class="top">
    <div class="modes" role="radiogroup" aria-label={t('eq.mode')} bind:this={tabs}>
      <span class={['pill', { ready: pillReady }]} style:width="{pillW}px" style:transform="translateX({pillX}px)" aria-hidden="true"></span>
      {#each MODES as mode (mode)}
        <button
          type="button"
          role="radio"
          aria-checked={eq.mode === mode}
          class={{ on: eq.mode === mode }}
          onclick={() => equalizer.update((d) => (d.mode = mode))}>{t(`eq.mode.${mode}`)}</button
        >
      {/each}
    </div>
    <Switch bare checked={eq.enabled} label={t('eq.enabled')} onchange={(on) => equalizer.update((d) => (d.enabled = on))} />
    <button class="reset" type="button" onclick={() => equalizer.update((d) => Object.assign(d, { ...defaultEq(), mode: d.mode }))}>{t('eq.reset')}</button>
  </div>

  <div class={{ stage: true, off: !eq.enabled }} style:height={stageH === null ? undefined : `${stageH}px`}>
   {#key eq.mode}
   <div class="body" bind:offsetHeight={pageH} in:fadeIn out:fadeOut>
    {#if eq.mode === 'simple'}
      <div class="simple">
        {#each bandNames as name, i (name)}
          <label class="slider">
            <span>{t(name)}</span>
            <Slider
              centered
              label={t(name)}
              min={-GAIN_LIMIT}
              max={GAIN_LIMIT}
              step={0.5}
              value={eq.simple[i] ?? 0}
              oninput={(v) => equalizer.update((d) => (d.simple[i] = v))}
            />
            <output>{sign(eq.simple[i] ?? 0)} dB</output>
          </label>
        {/each}
      </div>
    {:else}
      {#if eq.mode === 'advanced'}
        <div class="preset">
          <span>{t('eq.preset')}</span>
          <Select
            dark
            compact
            label={t('eq.preset')}
            placeholder={t('eq.preset.custom')}
            value={presetOf(eq.advanced) ?? ''}
            options={PRESETS.map((p) => ({ value: p.id, label: t(`eq.preset.${p.id}`) }))}
            onchange={(id) => {
              const p = PRESETS.find((x) => x.id === id);
              if (p) equalizer.update((d) => (d.advanced = [...p.gains]));
            }}
          />
        </div>
      {/if}
      <svg bind:this={svg} bind:clientWidth={W} class="curve" viewBox="0 0 {W} {H}" height={H} role="group" aria-label={t('eq.curve')} onpointermove={move} onpointerup={() => (dragging = -1)} onpointercancel={() => (dragging = -1)}>
        {#each [-12, 0, 12] as db (db)}
          <line class="grid" x1="0" x2={W} y1={yOf(db)} y2={yOf(db)} />
          <text class="axis" x="4" y={yOf(db) - 3}>{sign(db)}</text>
        {/each}
        {#each frequencyTicks(MIN_HZ, MAX_HZ, 0.1) as tick (tick.hz)}
          <line class="grid" x1={xOf(tick.hz)} x2={xOf(tick.hz)} y1="0" y2={H} />
          <text class="axis" x={xOf(tick.hz) + 3} y={H - 4}>{formatHz(tick.hz)}</text>
        {/each}
        <path class="line" d={path} />
        {#each handles as h, i (i)}
          <circle
            class={{ handle: true, picked: eq.mode === 'pro' && i === at }}
            cx={xOf(h.freq)}
            cy={yOf(h.gain)}
            r="9"
            tabindex="0"
            role="slider"
            aria-label={`${h.label} Hz`}
            aria-orientation="vertical"
            aria-valuemin={-GAIN_LIMIT}
            aria-valuemax={GAIN_LIMIT}
            aria-valuenow={h.gain}
            aria-valuetext={`${sign(h.gain)} dB`}
            onpointerdown={(e) => down(e, i)}
            onkeydown={(e) => key(e, i)}
          />
        {/each}
      </svg>
      {#if eq.mode === 'pro' && band}
        <div class="chips" role="tablist" aria-label={t('eq.bands')}>
          {#each eq.pro as b, i (i)}
            <button type="button" role="tab" aria-selected={i === at} class={{ on: i === at, dim: !b.on }} onclick={() => (selected = i)}>
              {formatHz(b.freq)}
            </button>
          {/each}
          <button class="add" type="button" disabled={eq.pro.length >= MAX_PRO_BANDS} aria-label={t('eq.add')} title={t('eq.add')} onclick={addBand}>+</button>
        </div>
        <div class="editor">
          <div class="field">
            <span>{t('eq.type')}</span>
            <Select
              dark
              compact
              label={t('eq.type')}
              value={band.type}
              options={BAND_TYPES.map((type) => ({ value: type, label: formatBandType(type, t) }))}
              onchange={(v) => equalizer.update((d) => d.pro[at] && (d.pro[at].type = v as BandType))}
            />
          </div>
          <div class="field">
            <span>{t('eq.freq')}</span>
            <Slider
              label={t('eq.freq')}
              min={0}
              max={1000}
              value={Math.round(freqPosition(band.freq, MIN_HZ, MAX_HZ) * 1000)}
              oninput={(v) => equalizer.update((d) => d.pro[at] && (d.pro[at].freq = hzOf((v / 1000) * W)))}
            />
            <output>{formatHz(band.freq)} Hz</output>
          </div>
          <div class="field">
            <span>{t('eq.gain')}</span>
            <Slider centered label={t('eq.gain')} min={-GAIN_LIMIT} max={GAIN_LIMIT} step={0.5} value={band.gain} oninput={(v) => equalizer.update((d) => d.pro[at] && (d.pro[at].gain = v))} />
            <output>{sign(band.gain)} dB</output>
          </div>
          <div class="field">
            <span>{t('eq.q')}</span>
            <Slider label={t('eq.q')} min={0.1} max={18} step={0.1} value={band.q} oninput={(v) => equalizer.update((d) => d.pro[at] && (d.pro[at].q = v))} />
            <output>{band.q.toFixed(1)}</output>
          </div>
          <div class="row">
            <Switch bare checked={band.on} label={t('eq.band.on')} onchange={(on) => equalizer.update((d) => d.pro[at] && (d.pro[at].on = on))} />
            <button type="button" class="reset" disabled={eq.pro.length <= 1} onclick={removeBand}><Icon name="trash" size={14} /> {t('eq.remove')}</button>
          </div>
        </div>
      {/if}
    {/if}
   </div>
   {/key}
  </div>
  {#if boost > HEADROOM_DB && eq.enabled}
    <p class="warn" role="status">{t('eq.headroom', { db: String(Math.round(boost)) })}</p>
  {/if}
</section>

<style>
  .eq {
    box-sizing: border-box;
    /* No wider than the player bar under it. */
    width: var(--player-w, min(100%, 880px));
    margin: 0 auto;
    display: grid;
    gap: 12px;
    padding: 14px 16px;
    border: 1px solid rgb(255 255 255 / 0.1);
    border-radius: var(--radius-m);
    /* Like the audio panel: the viewer is always dark, whatever the theme. */
    background: color-mix(in oklch, var(--accent) 12%, #0c0e16);
    color: #e9ebf3;
    font-size: 13px;
    --e-dim: rgb(255 255 255 / 0.62);
    --e-faint: rgb(255 255 255 / 0.4);
    --e-line: rgb(255 255 255 / 0.12);
    --e-fill: rgb(255 255 255 / 0.07);
  }
  .top {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }
  .modes {
    position: relative;
    display: inline-flex;
    padding: 2px;
    border-radius: var(--radius-s);
    background: var(--e-fill);
  }
  .modes button,
  .chips button,
  .reset {
    padding: 4px 10px;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    color: var(--e-dim);
    font: inherit;
    cursor: pointer;
  }
  .modes button {
    position: relative;
    z-index: 1;
    transition: color var(--m-view) ease-out;
  }
  .modes button.on {
    color: var(--accent-text);
  }
  .chips button.on {
    background: var(--accent);
    color: var(--accent-text);
  }
  /* The highlight is one shape that slides under the tabs, not a colour that jumps between them. */
  .pill {
    position: absolute;
    top: 2px;
    bottom: 2px;
    left: 0;
    border-radius: var(--radius-s);
    background: var(--accent);
  }
  .pill.ready {
    transition: transform var(--m-view) cubic-bezier(0.3, 0.8, 0.3, 1), width var(--m-view) cubic-bezier(0.3, 0.8, 0.3, 1);
  }
  .reset {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    border: 1px solid var(--e-line);
  }
  .row .reset {
    margin-left: 0;
  }
  .reset:disabled,
  .add:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .stage {
    position: relative;
    overflow: clip;
    overflow-clip-margin: 8px;
    transition: height var(--m-view) cubic-bezier(0.3, 0.8, 0.3, 1), opacity var(--m-micro) ease-out;
  }
  .stage.off {
    opacity: 0.45;
  }
  .body {
    display: grid;
    gap: 12px;
  }
  .simple {
    display: grid;
    gap: 10px;
  }
  .slider,
  .editor .field {
    display: grid;
    grid-template-columns: 90px 1fr 64px;
    align-items: center;
    gap: 10px;
    color: var(--e-dim);
  }
  output {
    text-align: right;
    color: #e9ebf3;
    font-variant-numeric: tabular-nums;
  }
  .preset {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--e-dim);
  }
  .curve {
    display: block;
    width: 100%;
    height: 150px;
    touch-action: none;
    border-radius: var(--radius-s);
    background: var(--e-fill);
  }
  .grid {
    stroke: var(--e-line);
    stroke-width: 1;
  }
  .axis {
    fill: var(--e-faint);
    font-size: 10px;
  }
  .line {
    fill: none;
    stroke: var(--accent);
    stroke-width: 2.5;
    stroke-linejoin: round;
  }
  .handle {
    fill: #0c0e16;
    stroke: var(--accent);
    stroke-width: 2.5;
    cursor: grab;
  }
  .handle:active {
    cursor: grabbing;
  }
  .handle.picked,
  .handle:focus-visible {
    fill: var(--accent);
    outline: none;
    stroke: var(--focus);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chips button {
    border: 1px solid var(--e-line);
  }
  .chips .dim {
    opacity: 0.5;
  }
  .editor {
    display: grid;
    gap: 10px;
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .warn {
    margin: 0;
    color: var(--warning);
  }
</style>
