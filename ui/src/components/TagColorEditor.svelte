<script lang="ts">
  /**
   * Edit one tag: its name and its colour. The colour can be picked on the square, typed as hex,
   * set with the RGB sliders or typed as HSV, and the preview shows the tag as it will look.
   */
  import Icon from './Icon.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { type Hsv, hsvToRgb, parseHex, rgbToHsv, toHex } from '../lib/color';

  let {
    name,
    color,
    onSave,
    onClose,
  }: {
    name: string;
    color: string | null;
    onSave: (name: string, color: string | null) => void | Promise<void>;
    onClose: () => void;
  } = $props();

  let dialog = $state<HTMLDialogElement>();
  let draft = $state('');
  let hasColor = $state(false);
  let hsv = $state<Hsv>({ h: 210, s: 0.6, v: 0.85 });
  let hexText = $state('');
  let saving = $state(false);
  const CHANNELS = ['r', 'g', 'b'] as const;

  const rgb = $derived(hsvToRgb(hsv));
  const hex = $derived(toHex(rgb));
  const shown = $derived(hasColor ? hex : null);
  const normalized = $derived(draft.trim().toLowerCase().replace(/\s+/g, '_'));

  export function open(): void {
    draft = name;
    const parsed = color ? parseHex(color) : null;
    hasColor = parsed !== null;
    if (parsed) hsv = rgbToHsv(parsed);
    hexText = parsed ? toHex(parsed) : '';
    dialog?.showModal();
  }

  $effect(() => {
    if (hasColor) hexText = hex;
  });

  function pick(next: Hsv): void {
    hsv = next;
    hasColor = true;
  }

  function setChannel(channel: 'r' | 'g' | 'b', value: number): void {
    if (Number.isNaN(value)) return;
    const next = { ...rgb, [channel]: Math.min(255, Math.max(0, value)) };
    pick(rgbToHsv(next));
  }

  function setHsv(part: 'h' | 's' | 'v', value: number): void {
    if (Number.isNaN(value)) return;
    pick({
      ...hsv,
      [part]: part === 'h' ? Math.min(360, Math.max(0, value)) : Math.min(1, Math.max(0, value / 100)),
    });
  }

  function onHex(text: string): void {
    hexText = text;
    const parsed = parseHex(text);
    if (parsed) pick(rgbToHsv(parsed));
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

  async function save(): Promise<void> {
    if (normalized === '' || saving) return;
    saving = true;
    try {
      await onSave(normalized, shown);
      dialog?.close();
    } finally {
      saving = false;
    }
  }
</script>

<dialog bind:this={dialog} class="dialog" aria-labelledby="tag-edit-title" onclose={onClose}>
  <div class="grid">
    <section class="left">
      <h2 id="tag-edit-title" class="visually-hidden">{t('tags.edit.title')}</h2>
      <label class="name">
        <span class="visually-hidden">{t('tags.edit.name')}</span>
        <input type="text" maxlength="64" autocomplete="off" spellcheck="false" bind:value={draft} />
        <Icon name="edit" size={16} />
      </label>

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
            {const value = $derived(rgb[key])}
            <label class="channel">
              <span>{key.toUpperCase()}</span>
              <input
                type="range"
                min="0"
                max="255"
                value={Math.round(value)}
                oninput={(e) => setChannel(key, e.currentTarget.valueAsNumber)}
              />
              <input
                type="number"
                min="0"
                max="255"
                value={Math.round(value)}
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
    </section>

    <section class="right">
      <button class="btn icon ghost close" type="button" aria-label={t('tags.manager.close')} onclick={() => dialog?.close()}>
        <Icon name="close" size={16} />
      </button>
      <div class="preview">
        <p class="label">{t('tags.edit.preview')}</p>
        <span class={['pill', { colored: !!shown }]} style:--c={shown ?? 'transparent'}>
          {#if shown}<span class="dot" style:background={shown}></span>{/if}
          <span>{normalized === '' ? '…' : normalized}</span>
        </span>
        <button class="btn ghost" type="button" disabled={!hasColor} onclick={() => (hasColor = false)}>
          {t('tags.edit.noColor')}
        </button>
      </div>
      <div class="actions">
        <button class="btn" type="button" onclick={() => dialog?.close()}>{t('tags.manager.cancel')}</button>
        <button class="btn primary" type="button" disabled={normalized === '' || saving} onclick={save}>
          {t('tags.edit.save')}
        </button>
      </div>
    </section>
  </div>
</dialog>

<style>
  .dialog {
    width: min(720px, calc(100vw - 32px));
    padding: 0;
    color: var(--text);
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
  }
  .dialog::backdrop {
    background: rgb(0 0 0 / 0.55);
  }
  .grid {
    display: grid;
    grid-template-columns: minmax(0, 1.25fr) minmax(0, 1fr);
  }
  .left {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 18px;
    border-right: 1px solid var(--border);
  }
  .name {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--border);
    color: var(--text-3);
  }
  .name input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    color: var(--text);
    font: inherit;
    font-size: 18px;
    font-weight: 600;
  }
  .name input:focus {
    outline: none;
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
  .right {
    position: relative;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    padding: 18px;
    min-height: 320px;
  }
  .close {
    align-self: flex-end;
  }
  .preview {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
  }
  .label {
    margin: 0;
    font-size: 12px;
    color: var(--text-3);
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 7px 16px;
    font-size: 16px;
    border: 1px dashed var(--border);
    border-radius: 999px;
    background: var(--surface-2);
  }
  .pill.colored {
    border: 1px solid color-mix(in srgb, var(--c) 55%, transparent);
    background: color-mix(in srgb, var(--c) 18%, var(--surface-2));
  }
  .dot {
    width: 11px;
    height: 11px;
    border-radius: 50%;
    box-shadow: 0 0 0 1px rgb(255 255 255 / 0.25);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  @media (max-width: 620px) {
    .grid {
      grid-template-columns: 1fr;
    }
    .left {
      border-right: 0;
      border-bottom: 1px solid var(--border);
    }
  }
</style>
