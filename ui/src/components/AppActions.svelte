<script lang="ts">
  /** App-wide buttons: lock everything, background jobs, settings. */
  import Icon from './Icon.svelte';
  import JobsIndicator from './JobsIndicator.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { library } from '../lib/state/library.svelte';

  let { onOpenSettings, small = false }: { onOpenSettings: () => void; small?: boolean } = $props();
</script>

<div class={['app-actions', { small }]}>
  <button
    class="btn icon"
    type="button"
    title={t('header.lockAll.hint')}
    aria-label={t('header.lockAll')}
    aria-keyshortcuts="Control+Shift+L"
    onclick={() => library.lockAll()}
  >
    <Icon name="shield" size={small ? 16 : 18} />
  </button>
  <JobsIndicator />
  <button class="btn icon" type="button" aria-label={t('settings.open')} onclick={onOpenSettings}>
    <Icon name="gear" size={small ? 16 : 18} />
  </button>
</div>

<style>
  .app-actions {
    display: flex;
    gap: 8px;
  }
  .small {
    gap: 4px;
  }
  .small :global(.btn.icon) {
    width: 28px;
    height: 28px;
    min-height: 28px;
  }
</style>
