<script lang="ts">
  /** A labelled on/off switch; the label and the hint stay readable to screen readers. */
  let {
    checked = $bindable(false),
    label,
    hint = '',
    disabled = false,
  }: { checked?: boolean; label: string; hint?: string; disabled?: boolean } = $props();
</script>

<label class={["switch", disabled && "disabled"]}>
  <input type="checkbox" role="switch" bind:checked {disabled} />
  <span class="track" aria-hidden="true"><span class="thumb"></span></span>
  <span class="text">
    <span class="label">{label}</span>
    {#if hint}<small>{hint}</small>{/if}
  </span>
</label>

<style>
  .switch {
    display: grid;
    grid-template-columns: auto 1fr;
    align-items: start;
    gap: 14px;
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    background: color-mix(in srgb, var(--surface-2) 70%, transparent);
    cursor: pointer;
    transition:
      border-color var(--m-micro) ease-out,
      background-color var(--m-micro) ease-out;
  }
  .switch:hover {
    border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
  }
  .switch.disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }
  input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }
  .track {
    position: relative;
    width: 40px;
    height: 22px;
    margin-top: 1px;
    border-radius: 11px;
    background: var(--surface-3);
    border: 1px solid var(--border);
    transition:
      background-color var(--m-view) ease-out,
      border-color var(--m-view) ease-out;
  }
  .thumb {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--text-2);
    transition:
      transform var(--m-view) cubic-bezier(0.3, 0.8, 0.3, 1),
      background-color var(--m-view) ease-out;
  }
  input:checked + .track {
    background: var(--accent);
    border-color: var(--accent);
  }
  input:checked + .track .thumb {
    transform: translateX(18px);
    background: var(--accent-text);
  }
  input:focus-visible + .track {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .label {
    font-weight: 500;
  }
  small {
    color: var(--text-2);
    line-height: 1.4;
  }
</style>
