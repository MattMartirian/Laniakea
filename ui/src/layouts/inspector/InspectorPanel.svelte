<script lang="ts">
  /**
   * Right-hand panel that follows the keyboard cursor: one item shows its
   * preview, quick actions and metadata; a multi-selection shows bulk
   * actions; nothing focused shows a summary of the open folder.
   */
  import Icon, { type IconName } from '../../components/Icon.svelte';
  import ItemDetails from '../../components/ItemDetails.svelte';
  import LockIcon from '../../components/LockIcon.svelte';
  import Preview from '../../components/Preview.svelte';
  import { actionLabel, runAction, type ItemAction } from '../../lib/actions';
  import { t } from '../../lib/i18n/index.svelte';
  import { library } from '../../lib/state/library.svelte';
  import { listing } from '../../lib/state/listing.svelte';
  import { selection } from '../../lib/state/selection.svelte';

  let { onOpen }: { onOpen: () => void } = $props();

  const ACTIONS: { action: ItemAction; icon: IconName }[] = [
    { action: 'download', icon: 'download' },
    { action: 'tag', icon: 'tag' },
    { action: 'move', icon: 'move' },
    { action: 'delete', icon: 'trash' },
  ];

  const zone = $derived(library.current?.zone ?? 'public');
  const item = $derived(listing.focused);
  const folder = $derived(library.current);
  const subfolders = $derived(folder ? folder.children.length : library.tree.length);
  const stateKey = $derived(
    zone === 'public' ? 'inspector.statePublic' : folder?.locked ? 'inspector.stateLocked' : 'inspector.stateOpen',
  );
</script>

<aside class="panel" aria-label={t('inspector.label')}>
  {#if selection.size > 1}
    <h2>{t('selection.count', { count: selection.size })}</h2>
    <p class="hint">{t('inspector.bulkHint')}</p>
    <div class="stack">
      {#each ACTIONS as { action, icon } (action)}
        <button
          class={['btn', { danger: action === 'delete' }]}
          type="button"
          onclick={() => runAction(action, selection.size, zone)}
        >
          <Icon name={icon} size={16} />
          {actionLabel(action, zone)}
        </button>
      {/each}
      <button class="btn ghost" type="button" onclick={() => selection.clear()}>
        <Icon name="close" size={16} />
        {t('selection.clear')}
      </button>
    </div>
  {:else if item && !folder?.locked}
    <button class="preview" type="button" aria-label={t('actions.open')} onclick={onOpen}>
      <span class="frame" style:--ratio={item.width / item.height}>
        <Preview id={item.id} kind={item.kind} iconSize={36} />
      </span>
    </button>
    <h2>{item.title}</h2>
    <div class="quick">
      <button class="btn primary" type="button" onclick={onOpen}>
        <Icon name="select" size={16} />
        {t('actions.open')}
      </button>
      {#each ACTIONS as { action, icon } (action)}
        <button
          class={['btn icon', { danger: action === 'delete' }]}
          type="button"
          title={actionLabel(action, zone)}
          aria-label={actionLabel(action, zone)}
          onclick={() => runAction(action, 1, zone)}
        >
          <Icon name={icon} size={16} />
        </button>
      {/each}
    </div>
    <ItemDetails {item} />
  {:else}
    <div class="folder">
      <span class="big">
        {#if zone !== 'public'}
          <LockIcon open={!folder?.locked} />
        {:else}
          <Icon name={folder ? 'folder' : 'home'} size={28} />
        {/if}
      </span>
      <h2>{folder ? (folder.zoneRoot ? t(`zone.${folder.zone}`) : folder.name) : t('zone.root')}</h2>
      <dl>
        <dt>{t('inspector.zone')}</dt>
        <dd>{t(`zone.${zone}`)}</dd>
        <dt>{t('inspector.state')}</dt>
        <dd>{t(stateKey)}</dd>
        {#if !folder?.locked}
          <dt>{t('detail.kind')}</dt>
          <dd>
            {t('inspector.subfolders', { count: subfolders })}{#if listing.ready},
              {t('list.itemCount', { count: listing.total })}{/if}
          </dd>
        {/if}
      </dl>
      {#if zone !== 'public' && !folder?.locked}
        <button class="btn" type="button" onclick={() => library.lockZone(zone)}>
          <Icon name="lock" size={16} />
          {t('header.lockZone', { zone: t(`zone.${zone}`) })}
        </button>
      {/if}
      <p class="hint">{t('inspector.empty')}</p>
    </div>
  {/if}
</aside>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: 12px;
    height: 100%;
    padding: 16px;
    overflow: auto;
    background: var(--surface-1);
    border-left: 1px solid var(--border);
  }
  h2 {
    margin: 0;
    font-size: 17px;
    line-height: 1.3;
  }
  .hint {
    margin: 0;
    font-size: 13px;
    color: var(--text-3);
  }
  .stack {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .stack .btn {
    justify-content: flex-start;
  }
  .preview {
    display: flex;
    justify-content: center;
    height: 240px;
    padding: 0;
    border: 0;
    background: var(--surface-2);
    border-radius: var(--radius-m);
    container-type: size;
    cursor: zoom-in;
  }
  .frame {
    align-self: center;
    width: min(100cqw, 100cqh * var(--ratio));
    aspect-ratio: var(--ratio);
    overflow: hidden;
    border-radius: var(--radius-s);
  }
  .quick {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .folder {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 12px;
  }
  .big {
    display: inline-flex;
    padding: 12px;
    border-radius: var(--radius-m);
    background: var(--surface-2);
    color: var(--text-2);
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 6px 12px;
    margin: 0;
    font-size: 13px;
  }
  dt {
    color: var(--text-3);
  }
  dd {
    margin: 0;
  }
</style>
