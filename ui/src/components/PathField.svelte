<script lang="ts">
  /** A path the user picks with the system's own window: what is chosen, and the button to choose. */
  import { t } from '../lib/i18n/index.svelte';

  let { label, path, empty, disabled = false, onpick }: { label: string; path: string; empty: string; disabled?: boolean; onpick: () => void } = $props();
</script>

<div class="field">
  <span>{label}</span>
  <div class="line">
    <code class={{ none: !path }} title={path}>{path || empty}</code>
    <button class="btn" type="button" {disabled} aria-label={`${label}: ${t('backup.pick')}`} onclick={onpick}>{t('backup.pick')}</button>
  </div>
</div>

<style>
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .field > span {
    font-weight: 600;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  code {
    flex: 1;
    min-width: 0;
    padding: 9px 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    border: 1px solid var(--border);
    border-radius: var(--radius-s);
    background: var(--surface-2);
    font-size: 13px;
  }
  .none {
    color: var(--text-3);
  }
</style>
