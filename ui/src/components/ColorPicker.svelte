<script lang="ts">
  /**
   * A colour picker: a saturation and value square, RGB sliders, a hue slider and the colour typed as hex or HSV.
   * `value` is `#rrggbb`; `onchange` gets every new colour as the user moves.
   */
  import { untrack } from 'svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { type Hsv, hsvToRgb, parseHex, rgbToHsv, toHex } from '../lib/color';

  let { value, onchange }: { value: string; onchange: (hex: string) => void } = $props();

  const CHANNELS = ['r', 'g', 'b'] as const;
  let hsv = $state<Hsv>(untrack(() => rgbToHsv(parseHex(value) ?? { r: 0, g: 0, b: 0 })));
  let hexText = $state(untrack(() => value));

  const rgb = $derived(hsvToRgb(hsv));
  const hex = $derived(toHex(rgb));

  // A colour set from outside moves the picker; the hue it already has is kept for greys.
  $effect(() => {
    const parsed = parseHex(value);
    if (parsed && toHex(parsed) !== hex) {
      const next = rgbToHsv(parsed);
      hsv = { h: next.s === 0 || next.v === 0 ? hsv.h : next.h, s: next.s, v: next.v };
    }
    hexText = value;
  });

  function pick(next: Hsv): void {
    hsv = next;
    hexText = toHex(hsvToRgb(next));
    onchange(hexText);
  }

  function setChannel(channel: 'r' | 'g' | 'b', amount: number): void {
    if (Number.isNaN(amount)) return;
    const next = { ...rgb, [channel]: Math.min(255, Math.max(0, amount)) };
    const out = rgbToHsv(next);
    pick({ h: out.s === 0 || out.v === 0 ? hsv.h : out.h, s: out.s, v: out.v });
  }

  function setHsv(part: 'h' | 's' | 'v', amount: number): void {
    if (Number.isNaN(amount)) return;
    pick({
      ...hsv,
      [part]: part === 'h' ? Math.min(360, Math.max(0, amount)) : Math.min(1, Math.max(0, amount / 100)),
    });
  }

  function onHex(text: string): void {
    hexText = text;
    const parsed = parseHex(text);
    if (parsed) {
      const out = rgbToHsv(parsed);
      hsv = { h: out.s === 0 || out.v === 0 ? hsv.h : out.h, s: out.s, v: out.v };
      onchange(toHex(parsed));
    }
  }

  /** Drags on the square: saturation to the right, value up. */
  function onSquare(event: PointerEvent): void {
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const move = (e: PointerEvent) =>
      pick({
        h: hsv.h,
        s: Math.min(1, Math.max(0, (e.clientX - box.left) / box.width)),
        v: 1 - Math.min(1, Math.max(0, (e.clientY - box.top) / box.height)),
      });
    move(event);
    const target = event.currentTarget as HTMLElement;
    target.setPointerCapture(event.pointerId);
    const stop = () => {
      target.removeEventListener('pointermove', move);
      target.removeEventListener('pointerup', stop);
    };
    target.addEventListener('pointermove', move);
    target.addEventListener('pointerup', stop);
  }

  function onSquareKey(event: KeyboardEvent): void {
    const step = event.shiftKey ? 0.1 : 0.02;
    const moves: Record<string, [number, number]> = {
      ArrowLeft: [-step, 0],
      ArrowRight: [step, 0],
      ArrowUp: [0, step],
      ArrowDown: [0, -step],
    };
    const move = moves[event.key];
    if (!move) return;
    event.preventDefault();
    pick({ h: hsv.h, s: Math.min(1, Math.max(0, hsv.s + move[0])), v: Math.min(1, Math.max(0, hsv.v + move[1])) });
  }
</script>

<div class="color-picker">
  <div class="picker">
    <div
      class="square"
      role="slider"
      tabindex="0"
      aria-label={t('tags.edit.square')}
      aria-valuetext={hex}
      aria-valuenow={Math.round(hsv.s * 100)}
      style:--hue={hsv.h}
      onpointerdown={onSquare}
      onkeydown={onSquareKey}
    >
      <span class="thumb" style:left="{hsv.s * 100}%" style:top="{(1 - hsv.v) * 100}%" style:background={hex}></span>
    </div>
    <div class="channels">
      {#each CHANNELS as key (key)}
        {const amount = $derived(rgb[key])}
        <label class="channel">
          <span>{key.toUpperCase()}</span>
          <input
            type="range"
            min="0"
            max="255"
            value={Math.round(amount)}
            oninput={(e) => setChannel(key, e.currentTarget.valueAsNumber)}
          />
          <input
            type="number"
            min="0"
            max="255"
            value={Math.round(amount)}
            aria-label={key.toUpperCase()}
            onchange={(e) => setChannel(key, e.currentTarget.valueAsNumber)}
          />
        </label>
      {/each}
    </div>
  </div>

  <label class="hue">
    <span>{t('tags.edit.hue')}</span>
    <input type="range" min="0" max="360" value={Math.round(hsv.h)} oninput={(e) => setHsv('h', e.currentTarget.valueAsNumber)} />
  </label>

  <div class="fields">
    <label>
      <span>HEX</span>
      <input
        type="text"
        maxlength="7"
        spellcheck="false"
        class={{ bad: hexText !== '' && !parseHex(hexText) }}
        value={hexText}
        oninput={(e) => onHex(e.currentTarget.value)}
      />
    </label>
    <div class="hsv">
      <span>HSV</span>
      <input type="number" min="0" max="360" aria-label="H" value={Math.round(hsv.h)} onchange={(e) => setHsv('h', e.currentTarget.valueAsNumber)} />
      <input type="number" min="0" max="100" aria-label="S" value={Math.round(hsv.s * 100)} onchange={(e) => setHsv('s', e.currentTarget.valueAsNumber)} />
      <input type="number" min="0" max="100" aria-label="V" value={Math.round(hsv.v * 100)} onchange={(e) => setHsv('v', e.currentTarget.valueAsNumber)} />
    </div>
  </div>
</div>

<style>
  .color-picker {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .picker {
    display: grid;
    grid-template-columns: 170px minmax(0, 1fr);
    gap: 14px;
  }
  .square {
    position: relative;
    width: 170px;
    height: 170px;
    border-radius: var(--radius-m);
    cursor: crosshair;
    touch-action: none;
    background:
      linear-gradient(to top, #000, transparent),
      linear-gradient(to right, #fff, hsl(calc(var(--hue) * 1deg) 100% 50%));
  }
  .thumb {
    position: absolute;
    width: 14px;
    height: 14px;
    translate: -50% -50%;
    border: 2px solid #fff;
    border-radius: 50%;
    box-shadow: 0 0 0 1px rgb(0 0 0 / 0.5);
    pointer-events: none;
  }
  .channels {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
  }
  .channel {
    display: grid;
    grid-template-columns: 14px minmax(0, 1fr) 52px;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }
  .channel input[type='range'] {
    width: 100%;
  }
  input[type='number'],
  .fields input[type='text'] {
    width: 100%;
    padding: 4px 6px;
    border: 1px solid var(--border);
    border-radius: var(--radius-s);
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    font-size: 13px;
  }
  .fields input.bad {
    border-color: var(--danger);
  }
  .hue {
    display: grid;
    grid-template-columns: 56px minmax(0, 1fr);
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }
  .hue input {
    width: 100%;
    height: 10px;
    appearance: none;
    border-radius: 5px;
    background: linear-gradient(to right, #f00, #ff0, #0f0, #0ff, #00f, #f0f, #f00);
  }
  .fields {
    display: grid;
    grid-template-columns: 1fr 1.4fr;
    gap: 12px;
    font-size: 13px;
  }
  .fields label,
  .hsv {
    display: grid;
    grid-template-columns: 34px minmax(0, 1fr);
    align-items: center;
    gap: 6px;
  }
  .hsv {
    grid-template-columns: 34px repeat(3, minmax(0, 1fr));
  }
</style>
