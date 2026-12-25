<script lang="ts">
  /**
   * Back: to the folder visited before, or to the one above, as the user chose. Right-click picks which; the
   * button stays when there is nowhere to go (dimmed), so that the choice can still be made.
   */
  import Icon from './Icon.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { library } from '../lib/state/library.svelte';
  import { settings } from '../lib/state/settings.svelte';
  import { contextMenu } from '../lib/state/contextmenu.svelte';

  const label = $derived(t(`header.back.${settings.backMode}`));
  const enabled = $derived(settings.backMode === 'history' ? library.canGoBack : library.canGoUp);

  function go(): void {
    if (!enabled) return;
    if (settings.backMode === 'history') library.goBack();
    else library.goUp();
  }

  function menu(event: MouseEvent): void {
    event.preventDefault();
    event.stopPropagation();
    const choice = (mode: 'history' | 'parent') => ({
      id: mode,
      icon: (mode === 'history' ? 'back' : 'up') as 'back' | 'up',
      label: () => t(`header.back.${mode}`),
      checked: () => settings.backMode === mode,
      run: () => settings.setBackMode(mode),
    });
    contextMenu.openActions(event.clientX, event.clientY, t('header.back.label'), [choice('history'), choice('parent')]);
  }
</script>

<button
  class="btn icon ghost back"
  type="button"
  title={label}
  aria-label={label}
  aria-disabled={!enabled}
  onclick={go}
  oncontextmenu={menu}
>
  <Icon name={settings.backMode === 'history' ? 'back' : 'up'} />
</button>

<style>
  .back {
    align-self: center;
  }
  .back[aria-disabled='true'] {
    opacity: 0.4;
    cursor: default;
  }
</style>
