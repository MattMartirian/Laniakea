<script lang="ts">
  /** App-wide buttons: lock everything, background jobs, settings. */
  import Icon from './Icon.svelte';
  import JobsIndicator from './JobsIndicator.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { library } from '../lib/state/library.svelte';

  let { onOpenSettings }: { onOpenSettings: () => void } = $props();
</script>

<div class="app-actions">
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
  <button class="btn icon" type="button" aria-label={t('settings.open')} onclick={onOpenSettings}>
    <Icon name="gear" />
  </button>
</div>

<style>
  .app-actions {
    display: flex;
    gap: 8px;
  }
</style>
