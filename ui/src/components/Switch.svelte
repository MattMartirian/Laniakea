<script lang="ts">
  import { untrack, type Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { motion } from '../lib/motion/index.svelte';

  /**
   * A pill switch with a label and an optional short hint. `onhelp` adds a "?" button; the caller shows
   * the explanation. `flat` drops the card: the switch sits on the right of a plain row with a thin divider
   * under it (the last one has none), for lists such as Settings. `actions` adds controls after the label. The knob follows a spring: it stretches while it moves, squashes a little as it
   * lands and settles with a small bounce. A click in the middle of the motion simply gives the spring
   * a new target, so it turns around from where it is. Reduced motion uses the same spring without
   * the bounce or the stretch; no motion jumps. It is a real checkbox with role "switch", so the
   * keyboard and screen readers treat it as an on/off control.
   */
  let {
    checked = $bindable(false),
    label,
    hint = '',
    onhelp,
    disabled = false,
    flat = false,
    bare = false,
    actions,
    onchange,
  }: {
    checked?: boolean;
    label: string;
    hint?: string;
    onhelp?: () => void;
    disabled?: boolean;
    flat?: boolean;
    /** No card and no padding, and the label takes the colour around it: for a panel that is always dark. */
    bare?: boolean;
    actions?: Snippet;
    /** Called with the new value after the user flips the switch (not when `checked` is set from outside). */
    onchange?: (on: boolean) => void;
  } = $props();

  /** The knob's place, 0 (off) to 1 (on), and its speed. */
  let x = $state(untrack(() => (checked ? 1 : 0)));
  let v = $state(0);

  $effect(() => {
    const target = checked ? 1 : 0;
    const level = motion.level;
    if (level === 'none') {
      x = target;
      v = 0;
      return;
    }
    const k = 380;
    const c = level === 'full' ? 19 : 2 * Math.sqrt(k);
    let last = performance.now();
    let frame = 0;
    const step = (now: number): void => {
      const dt = Math.min(0.032, (now - last) / 1000);
      last = now;
      v += (-k * (x - target) - c * v) * dt;
      x += v * dt;
      if (Math.abs(x - target) < 0.002 && Math.abs(v) < 0.02) {
        x = target;
        v = 0;
        return;
      }
      frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  });

  // Faster knob, longer and flatter knob, with the same area.
  const stretch = $derived(motion.level === 'full' ? 1 + Math.min(Math.abs(v) * 0.07, 0.32) : 1);
</script>

<div class={['row', flat && 'flat', bare && 'bare', disabled && 'disabled']}>
  <label class="main">
    <input class="box" type="checkbox" role="switch" bind:checked {disabled} onchange={(e) => onchange?.(e.currentTarget.checked)} />
    <span class="pill" style:--p={Math.max(0, Math.min(1, x))} aria-hidden="true">
      <span class="knob" style:transform="translateX({x * 16}px) scale({stretch}, {1 / stretch})"></span>
    </span>
    <span class="text">
      <span class="label">{label}</span>
      {#if hint}<small>{hint}</small>{/if}
    </span>
  </label>
  {@render actions?.()}
  {#if onhelp}
    <button class="btn icon ghost ask" type="button" aria-label={t('wizard.help')} title={t('wizard.help')} onclick={onhelp}>
      <Icon name="help" size={20} />
    </button>
  {/if}
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    background: var(--surface-2);
    transition: border-color var(--m-micro) ease-out;
  }
  .row:hover {
    border-color: var(--text-3);
  }
  .row.disabled {
    opacity: 0.55;
  }
  .bare,
  .bare:hover {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
  }
  .bare .pill {
    width: 32px;
    height: 18px;
    border-radius: 9px;
    border-color: color-mix(in srgb, var(--accent) calc(var(--p) * 100%), rgb(255 255 255 / 0.2));
    background: color-mix(in srgb, var(--accent) calc(var(--p) * 100%), rgb(255 255 255 / 0.14));
  }
  .bare .knob {
    width: 12px;
    height: 12px;
    background: color-mix(in srgb, #fff calc(var(--p) * 100%), rgb(255 255 255 / 0.72));
  }
  .flat {
    padding: 12px 2px;
    border: 0;
    border-bottom: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
    border-radius: 0;
    background: none;
  }
  .flat:last-child {
    border-bottom: 0;
  }
  .flat:hover {
    border-color: color-mix(in srgb, var(--border) 70%, transparent);
  }
  .flat .main {
    flex-direction: row-reverse;
    justify-content: space-between;
    gap: 18px;
  }
  .flat .text {
    flex: 1;
  }
  .flat small {
    font-size: 12.5px;
    line-height: 1.45;
    color: var(--text-3);
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 12px;
    cursor: pointer;
  }
  .disabled .main {
    cursor: not-allowed;
  }
  /* The real checkbox stays in place, invisible, so it keeps focus and keyboard behaviour. */
  .box {
    position: absolute;
    opacity: 0;
    width: 1px;
    height: 1px;
  }
  .pill {
    position: relative;
    flex: none;
    width: 36px;
    height: 20px;
    border-radius: 10px;
    border: 1px solid color-mix(in srgb, var(--accent) calc(var(--p) * 100%), var(--border));
    background: color-mix(in srgb, var(--accent) calc(var(--p) * 100%), var(--surface-3));
  }
  .knob {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--bg) calc(var(--p) * 100%), var(--text-2));
  }
  .box:focus-visible + .pill {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  small {
    color: var(--text-2);
  }
  .ask {
    flex: none;
    width: 32px;
    height: 32px;
    color: var(--text-2);
  }
  .ask:hover {
    color: var(--accent);
  }
</style>
