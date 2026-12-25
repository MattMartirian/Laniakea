<script lang="ts">
  import Icon from './Icon.svelte';
  import AppActions from './AppActions.svelte';
  import ViewBar from './ViewBar.svelte';
  import type { FolderNode } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { library, ROOT_ID } from '../lib/state/library.svelte';
  import { settings } from '../lib/state/settings.svelte';
  import { contextMenu } from '../lib/state/contextmenu.svelte';

  let {
    onOpenSettings,
    onToggleSidebar,
    toolbar = false,
    appActions = true,
    alwaysShowMenu = false,
  }: {
    onOpenSettings: () => void;
    onToggleSidebar: () => void;
    /** Sort order and view mode next to the title. */
    toolbar?: boolean;
    /** Lock all, jobs and settings. */
    appActions?: boolean;
    /** Sidebar button on wide screens too (collapsible sidebar). */
    alwaysShowMenu?: boolean;
  } = $props();

  function label(node: FolderNode): string {
    return node.zoneRoot ? t(`zone.${node.zone}`) : node.name;
  }

  const title = $derived(library.current ? label(library.current) : t('zone.root'));
  const zone = $derived(library.current?.zone ?? 'public');
  const backLabel = $derived(t(`header.back.${settings.backMode}`));
  const backEnabled = $derived(settings.backMode === 'history' ? library.canGoBack : library.canGoUp);

  function goBack(): void {
    if (settings.backMode === 'history') library.goBack();
    else library.goUp();
  }

  /** Right-click: the two things Back can mean; the one chosen stays as what a click does. */
  function backMenu(event: MouseEvent): void {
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
  const canLockZone = $derived(zone !== 'public' && !library.current?.locked);
</script>

<header class="header">
  <button
    class={['btn icon ghost menu', { always: alwaysShowMenu }]}
    type="button"
    aria-label={t('sidebar.toggle')}
    onclick={onToggleSidebar}
  >
    <Icon name="menu" />
  </button>

  <button
    class="btn icon ghost back"
    type="button"
    title={backLabel}
    aria-label={backLabel}
    aria-disabled={!backEnabled}
    onclick={() => backEnabled && goBack()}
    oncontextmenu={backMenu}
  >
    <Icon name={settings.backMode === 'history' ? 'back' : 'up'} />
  </button>

  <div class="titles">
    <nav aria-label={t('header.breadcrumb')} hidden={library.path.length === 0}>
      <ol class="crumbs">
        <li>
          <button type="button" class="crumb" onclick={() => library.navigate(ROOT_ID)}>
            {t('zone.root')}
          </button>
        </li>
        {#each library.path.slice(0, -1) as node (node.id)}
          <li>
            <span class="sep" aria-hidden="true">/</span>
            <button type="button" class="crumb" onclick={() => library.navigate(node.id)}>
              {label(node)}
            </button>
          </li>
        {/each}
      </ol>
    </nav>
    <h1>{title}</h1>
  </div>

  <div class="actions">
    {#if canLockZone}
      <button class="btn" type="button" onclick={() => library.lockZone(zone)}>
        <Icon name="lock" />
        {t('header.lockZone', { zone: t(`zone.${zone}`) })}
      </button>
    {/if}
    {#if toolbar}<ViewBar />{/if}
    {#if toolbar && appActions}<span class="divider" aria-hidden="true"></span>{/if}
    {#if appActions}<AppActions {onOpenSettings} />{/if}
  </div>
</header>

<style>
  .header {
    display: flex;
    align-items: flex-end;
    gap: 12px;
    padding: 14px 20px 12px;
    border-bottom: 1px solid var(--border);
  }
  .menu {
    display: none;
  }
  .titles {
    flex: 1;
    min-width: 0;
  }
  .crumbs {
    display: flex;
    flex-wrap: wrap;
    margin: 0 0 2px;
    padding: 0;
    list-style: none;
    font-size: 12px;
    color: var(--text-3);
  }
  .sep {
    margin: 0 6px;
  }
  .crumb {
    padding: 0;
    border: 0;
    background: none;
    color: var(--text-2);
  }
  .crumb:hover {
    color: var(--text);
    text-decoration: underline;
  }
  h1 {
    margin: 0;
    font-size: 22px;
    font-weight: 650;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .back {
    align-self: center;
  }
  .back[aria-disabled='true'] {
    opacity: 0.4;
    cursor: default;
  }

  .menu.always {
    display: inline-flex;
    align-self: center;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .divider {
    width: 1px;
    height: 20px;
    margin: 0 4px;
    background: var(--border);
  }
  @media (max-width: 760px) {
    .menu {
      display: inline-flex;
    }
    .header {
      align-items: center;
      padding: 10px 12px;
    }
  }
</style>
