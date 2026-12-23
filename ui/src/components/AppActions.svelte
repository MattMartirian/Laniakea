<script lang="ts">
  /** App-wide buttons: lock everything, background jobs, settings. */
  import Icon from './Icon.svelte';
  import JobsIndicator from './JobsIndicator.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { dialogs } from '../lib/state/dialogs.svelte';
  import { library } from '../lib/state/library.svelte';

  let {
    onOpenSettings,
    caption = false,
  }: {
    onOpenSettings: () => void;
    /** Flat, full-height buttons that sit next to the window's own controls. */
    caption?: boolean;
  } = $props();
</script>

<div class={['app-actions', { caption }]}>
  <button
    class="btn icon"
    type="button"
    title={t('header.lockAll.hint')}
    aria-label={t('header.lockAll')}
    aria-keyshortcuts="Control+Shift+L"
    onclick={() => library.lockAll()}
  >
    <Icon name="shield" />
  </button>
  <JobsIndicator />
  <button class="btn icon" type="button" title={t('trash.open')} aria-label={t('trash.open')} onclick={() => (dialogs.trashOpen = true)}>
    <Icon name="trash" />
  </button>
  <button class="btn icon" type="button" aria-label={t('settings.open')} onclick={onOpenSettings}>
    <Icon name="gear" />
  </button>
</div>

<style>
  .caption :global(.btn.icon) {
    width: 46px;
    height: auto;
    min-height: 0;
    border: 0;
    border-radius: 0;
    background: none;
    color: var(--text-2);
  }
  .caption :global(.btn.icon:hover) {
    background: var(--surface-3);
    color: var(--text);
  }
  .app-actions {
    display: flex;
    gap: 8px;
  }
  .app-actions.caption {
    align-self: stretch;
    gap: 0;
  }
</style>
