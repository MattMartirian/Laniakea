<script lang="ts">
  /** A labelled check row in the style of Settings; the label and the hint stay readable to screen readers. */
  let {
    checked = $bindable(false),
    label,
    hint = '',
    disabled = false,
  }: { checked?: boolean; label: string; hint?: string; disabled?: boolean } = $props();
</script>

<label class={['row', disabled && 'disabled']}>
  <input type="checkbox" bind:checked {disabled} />
  <span class="text">
    <span class="label">{label}</span>
    {#if hint}<small>{hint}</small>{/if}
  </span>
</label>

<style>
  .row {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    background: var(--surface-2);
    cursor: pointer;
    transition: border-color var(--m-micro) ease-out;
  }
  .row:hover {
    border-color: var(--text-3);
  }
  .row.disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }
  input {
    margin-top: 3px;
    accent-color: var(--accent);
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
</style>
