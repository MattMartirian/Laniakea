<script lang="ts">
  import Icon from '../Icon.svelte';
  import Reveal from './Reveal.svelte';
  import { t } from '../../lib/i18n/index.svelte';

  /**
   * A pill switch with a label and an optional short hint. `help` adds a "?" button that opens a longer
   * explanation under the row. The knob and the colour ease between states with CSS transitions, so a
   * second click mid-way turns around from where the knob is. It is a real checkbox with role "switch",
   * so the keyboard and screen readers treat it as an on/off control.
   */
  let {
    checked = $bindable(false),
    label,
    hint = '',
    help = '',
    disabled = false,
  }: { checked?: boolean; label: string; hint?: string; help?: string; disabled?: boolean } = $props();

  let helpOpen = $state(false);
</script>

<div class={['row', disabled && 'disabled']}>
  <div class="line">
    <label class="main">
      <input class="box" type="checkbox" role="switch" bind:checked {disabled} />
      <span class="pill" aria-hidden="true"><span class="knob"></span></span>
      <span class="text">
        <span class="label">{label}</span>
        {#if hint}<small>{hint}</small>{/if}
      </span>
    </label>
    {#if help}
      <button
        class={['btn icon ghost ask', helpOpen && 'on']}
        type="button"
        aria-expanded={helpOpen}
        aria-label={t('wizard.help')}
        title={t('wizard.help')}
        onclick={() => (helpOpen = !helpOpen)}
      >
        <Icon name="help" size={16} />
      </button>
    {/if}
  </div>
  {#if help}
    <Reveal open={helpOpen}><p class="help">{help}</p></Reveal>
  {/if}
</div>

<style>
  .row {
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
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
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
    background: var(--surface-3);
    border: 1px solid var(--border);
    transition:
      background-color var(--m-view) cubic-bezier(0.3, 0.8, 0.3, 1),
      border-color var(--m-view) cubic-bezier(0.3, 0.8, 0.3, 1);
  }
  .knob {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--text-2);
    transition:
      transform var(--m-view) cubic-bezier(0.3, 0.8, 0.3, 1),
      background-color var(--m-view) cubic-bezier(0.3, 0.8, 0.3, 1);
  }
  .box:checked + .pill {
    background: var(--accent);
    border-color: var(--accent);
  }
  .box:checked + .pill .knob {
    transform: translateX(16px);
    background: var(--bg);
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
    color: var(--text-3);
  }
  .ask.on {
    color: var(--accent);
  }
  .help {
    margin: 0;
    padding-top: 2px;
    color: var(--text-2);
    font-size: 13px;
    line-height: 1.5;
  }
</style>
