<script lang="ts">
  /**
   * The trash screen: what was deleted from a zone, as a list, with where each thing was and two actions per
   * line. A protected zone's trash only has a tab while that zone is open. Deleting for good asks a second
   * time on the line itself, because it cannot be undone.
   */
  import { SvelteSet } from 'svelte/reactivity';
  import Icon from './Icon.svelte';
  import Thumb from './Thumb.svelte';
  import { api } from '../lib/api';
  import type { TrashEntry, ZoneKind } from '../lib/api/types';
  import { formatDate, formatSize } from '../lib/format';
  import { t } from '../lib/i18n/index.svelte';
  import { errorText } from '../lib/library-actions';
  import { mCollapse, mFade } from '../lib/motion/transitions';
  import { deletePolicy } from '../lib/state/deletepolicy.svelte';
  import { dialogs } from '../lib/state/dialogs.svelte';
  import { library } from '../lib/state/library.svelte';
  import { toasts } from '../lib/state/toasts.svelte';

  /** Days an entry waits before it is deleted for good (the service's own limit). */
  const KEEP_DAYS = 30;
  const DAY = 86_400_000;
  const ZONES: ZoneKind[] = ['public', 'private', 'hidden'];

  let dialog = $state<HTMLDialogElement>();
  let zone = $state<ZoneKind>('public');
  let entries = $state<TrashEntry[]>([]);
  let loaded = $state(false);
  /** The line (or `all`) waiting for the second click that deletes it for good. */
  let confirming = $state<string | null>(null);
  let busy = $state(false);
  const broken = new SvelteSet<string>();

  /** Public, and each protected zone while it is open. Hidden never shows a tab until it is open. */
  const zones = $derived(ZONES.filter((z) => z === 'public' || library.tree.some((node) => node.zone === z && !node.locked)));

  $effect(() => {
    if (dialogs.trashOpen && dialog && !dialog.open) {
      zone = 'public';
      dialog.showModal();
    }
  });

  $effect(() => {
    if (!zones.includes(zone)) zone = 'public';
  });

  $effect(() => {
    if (dialogs.trashOpen) void load(zone);
  });

  async function load(wanted: ZoneKind): Promise<void> {
    loaded = false;
    confirming = null;
    try {
      const list = await api.listTrash(wanted);
      if (wanted === zone) entries = list;
    } catch (err) {
      if (wanted === zone) entries = [];
      toasts.show(errorText(err));
    } finally {
      if (wanted === zone) loaded = true;
    }
  }

  function close(): void {
    dialog?.close();
  }

  function daysLeft(entry: TrashEntry): number {
    return Math.max(0, KEEP_DAYS - Math.floor((Date.now() - entry.deleted) / DAY));
  }

  function leftText(entry: TrashEntry): string {
    const days = daysLeft(entry);
    return days === 0 ? t('trash.left.today') : days === 1 ? t('trash.left.tomorrow') : t('trash.left', { count: days });
  }

  function whereText(entry: TrashEntry): string {
    const parent = entry.kind === 'folder' ? entry.path.split('/').slice(0, -1).join('/') : entry.path;
    if (parent === '') return t('trash.wasRoot', { zone: t(`zone.${entry.zone}`) });
    return t('trash.was', { path: [t(`zone.${entry.zone}`), ...parent.split('/')].join(' / ') });
  }

  /** What hid its name still does. */
  const nameOf = (entry: TrashEntry): string => entry.name || t(entry.kind === 'folder' ? 'vault.unnamed' : 'vault.file.unnamed');

  /** The data line of a row: where it was, what it is, and when it goes. */
  function metaText(entry: TrashEntry): string {
    return [infoText(entry), whereText(entry), t('trash.deleted', { date: formatDate(entry.deleted) }), leftText(entry)].join(' · ');
  }

  function infoText(entry: TrashEntry): string {
    if (entry.vault) return t(entry.kind === 'folder' ? 'vault.badge' : 'vault.file.badge');
    if (entry.kind === 'folder') return entry.items === 0 ? t('trash.folder.none') : t('trash.folder', { count: entry.items });
    const parts = [formatSize(entry.size)];
    if (entry.width > 0) parts.push(`${entry.width} × ${entry.height}`);
    if (entry.modified > 0) parts.push(formatDate(entry.modified));
    return parts.join(' · ');
  }

  async function act(work: () => Promise<void>): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      await work();
    } catch (err) {
      toasts.show(errorText(err));
    } finally {
      busy = false;
    }
  }

  const restore = (entry: TrashEntry) =>
    act(async () => {
      await api.restoreTrash(entry.zone, entry.id);
      entries = entries.filter((e) => e.id !== entry.id);
      toasts.show(t('trash.restored', { name: nameOf(entry) }));
      await library.refresh();
    });

  const purge = (entry: TrashEntry) =>
    act(async () => {
      await api.purgeTrash(entry.zone, entry.id);
      entries = entries.filter((e) => e.id !== entry.id);
      confirming = null;
      toasts.show(t('trash.purged'));
    });

  const emptyAll = () =>
    act(async () => {
      await api.emptyTrash(zone);
      entries = [];
      confirming = null;
      toasts.show(t('trash.emptied'));
    });

  function onTabKey(event: KeyboardEvent): void {
    const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0;
    if (!step) return;
    event.preventDefault();
    zone = zones[(zones.indexOf(zone) + step + zones.length) % zones.length];
    document.getElementById(`trash-tab-${zone}`)?.focus();
  }
</script>

<dialog bind:this={dialog} class="dialog" aria-labelledby="trash-title" onclose={() => (dialogs.trashOpen = false)}>
  <header class="head">
    <div class="titles">
      <h2 id="trash-title">{t('trash.title')}</h2>
      <p>{t('trash.lead')}</p>
    </div>
    {#if entries.length > 0}
      {#if confirming === 'all'}
        <span class="ask" in:mFade>
          {t('trash.emptyAll.ask')}
          <button class="btn danger" type="button" disabled={busy} onclick={emptyAll}>{t('trash.emptyAll.confirm')}</button>
          <button class="btn" type="button" onclick={() => (confirming = null)}>{t('common.cancel')}</button>
        </span>
      {:else}
        <button class="btn ghost" type="button" onclick={() => (confirming = 'all')}>
          <Icon name="trash" size={16} />
          {t('trash.emptyAll')}
        </button>
      {/if}
    {/if}
  </header>

  {#if zones.length > 1}
    <div class="tabs" role="tablist" tabindex="-1" onkeydown={onTabKey}>
      {#each zones as z (z)}
        <button
          id={`trash-tab-${z}`}
          class={['tab', { on: zone === z }]}
          type="button"
          role="tab"
          aria-selected={zone === z}
          tabindex={zone === z ? 0 : -1}
          onclick={() => (zone = z)}
        >
          {t(`zone.${z}`)}
        </button>
      {/each}
    </div>
  {/if}

  <div class="body" role="tabpanel" aria-labelledby={`trash-tab-${zone}`}>
    {#if !loaded}
      <p class="status">{t('trash.loading')}</p>
    {:else if entries.length === 0}
      <div class="empty" in:mFade>
        <Icon name="trash" size={28} />
        <strong>{t('trash.empty')}</strong>
        <span>{deletePolicy.policy[zone] ? t('trash.empty.forever') : t('trash.empty.hint')}</span>
      </div>
    {:else}
      <ul class="list">
        {#each entries as entry (entry.id)}
          {const url = $derived(api.trashThumbUrl(entry))}
          <li class="entry" out:mCollapse>
            <span class="thumb">
              {#if url && !broken.has(entry.id)}
                <img src={url} alt="" loading="lazy" onerror={() => broken.add(entry.id)} />
              {:else}
                <Thumb kind={entry.kind === 'folder' ? 'folder' : entry.vault ? 'file' : 'image'} />
              {/if}
            </span>
            <span class="text">
              <span class="name">{nameOf(entry)}</span>
              <span class="meta" title={metaText(entry)}>{metaText(entry)}</span>
            </span>
            {#if entry.tags.length > 0 && confirming !== entry.id}
              <span class="tags">
                {#each entry.tags.slice(0, 3) as tag (tag)}<span class="tag">{tag}</span>{/each}
              </span>
            {/if}
            <span class="actions">
              {#if confirming === entry.id}
                <span class="ask" in:mFade>
                  {t('trash.purge.ask')}
                  <button class="btn danger" type="button" disabled={busy} onclick={() => purge(entry)}>{t('trash.purge.confirm')}</button>
                  <button class="btn" type="button" onclick={() => (confirming = null)}>{t('common.cancel')}</button>
                </span>
              {:else}
                <button
                  class="btn icon ghost"
                  type="button"
                  disabled={busy}
                  title={t('trash.restore')}
                  aria-label={`${t('trash.restore')}: ${nameOf(entry)}`}
                  onclick={() => restore(entry)}
                >
                  <Icon name="restore" size={18} />
                </button>
                <button
                  class="btn icon ghost danger-text"
                  type="button"
                  disabled={busy}
                  title={t('trash.purge')}
                  aria-label={`${t('trash.purge')}: ${nameOf(entry)}`}
                  onclick={() => (confirming = entry.id)}
                >
                  <Icon name="trash" size={18} />
                </button>
              {/if}
            </span>
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  <footer class="foot">
    <button class="btn primary" type="button" onclick={close}>{t('common.done')}</button>
  </footer>
</dialog>

<style>
  .dialog {
    width: min(900px, calc(100vw - 32px));
    height: min(82vh, 680px);
    padding: 0;
    overflow: clip;
    color: var(--text);
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
  }
  .dialog[open] {
    display: flex;
    flex-direction: column;
  }
  .dialog::backdrop {
    background: rgb(0 0 0 / 0.55);
  }
  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    padding: 22px 28px 12px;
  }
  h2 {
    margin: 0 0 4px;
    font-size: 20px;
  }
  .titles p {
    margin: 0;
    color: var(--text-2);
  }
  .tabs {
    display: flex;
    gap: 6px;
    padding: 0 28px 12px;
  }
  .tab {
    padding: 5px 14px;
    color: var(--text-2);
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 999px;
    cursor: pointer;
    transition:
      color var(--m-micro) ease-out,
      border-color var(--m-micro) ease-out,
      background var(--m-micro) ease-out;
  }
  .tab:hover {
    color: var(--text);
  }
  .tab.on {
    color: var(--text);
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 18%, var(--surface-2));
  }
  .body {
    flex: 1;
    min-height: 0;
    padding: 0 20px;
    overflow-y: auto;
    border-top: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
  }
  .status {
    margin: 24px 0;
    color: var(--text-2);
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 64px 16px;
    text-align: center;
    color: var(--text-3);
  }
  .empty strong {
    color: var(--text);
    font-weight: 600;
  }
  .list {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .entry {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 52px;
    padding: 0 4px 0 8px;
    border-bottom: 1px solid color-mix(in srgb, var(--border) 60%, transparent);
    transition: background-color var(--m-micro) ease-out;
  }
  .entry:hover {
    background: var(--surface-2);
  }
  .thumb {
    display: grid;
    place-items: center;
    flex: none;
    width: 36px;
    height: 36px;
    overflow: hidden;
    border-radius: var(--radius-s);
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .name {
    overflow: hidden;
    color: var(--text);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta {
    overflow: hidden;
    color: var(--text-3);
    font-size: 12px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tags {
    display: flex;
    gap: 4px;
    max-width: 30%;
    overflow: hidden;
  }
  .tag {
    padding: 2px 8px;
    color: var(--text-2);
    font-size: 12px;
    white-space: nowrap;
    background: var(--surface-3);
    border-radius: 999px;
  }
  .actions {
    display: flex;
    flex: none;
    align-items: center;
    gap: 2px;
  }
  .ask {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--text-2);
  }
  .danger-text {
    color: var(--danger);
  }
  .foot {
    display: flex;
    justify-content: flex-end;
    padding: 12px 28px;
    border-top: 1px solid var(--border);
  }
  @media (max-width: 760px) {
    .tags {
      display: none;
    }
  }
</style>
