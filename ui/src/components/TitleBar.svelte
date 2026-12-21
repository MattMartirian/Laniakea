<script lang="ts">
  import AppActions from './AppActions.svelte';
  import { t } from '../lib/i18n/index.svelte';

  /** With it, the bar also holds the app-wide buttons (lock all, jobs, settings). */
  let { onOpenSettings }: { onOpenSettings?: () => void } = $props();

  // Window buttons only make sense inside the Tauri window; in a browser the
  // bar just shows the product name. Tauri wiring comes with laniakea-desktop.
  const inDesktopShell = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
</script>

<header class="titlebar" data-tauri-drag-region>
  <span class="brand">LANIAKEA</span>
  <span class="sep" aria-hidden="true">|</span>
  <span class="tagline">{t('app.tagline')}</span>
  {#if onOpenSettings}
    <div class="actions"><AppActions {onOpenSettings} small /></div>
  {/if}
  {#if inDesktopShell}
    <div class="window-buttons"><!-- minimize / maximize / close, wired by Tauri --></div>
  {/if}
</header>

<style>
  .titlebar {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 34px;
    padding: 0 14px;
    background: var(--surface-1);
    border-bottom: 1px solid var(--border);
    font-size: 13px;
    user-select: none;
  }
  .brand {
    font-weight: 700;
    letter-spacing: 0.12em;
  }
  .sep,
  .tagline {
    color: var(--text-2);
  }
  .actions {
    margin-left: auto;
  }
  .window-buttons {
    margin-left: auto;
  }
  .actions + .window-buttons {
    margin-left: 8px;
  }
</style>
