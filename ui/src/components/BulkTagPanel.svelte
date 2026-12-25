<script lang="ts">
  /**
   * Tags for the whole selection at once. Each tag shows whether it is on all of the chosen files, on
   * some or on none, and one click gives it to all of them or takes it off all of them. It reads only the
   * tags this session can read, and the files it counts are those of Public and the open zones. A change
   * can be undone from the message that follows it.
   */
  import Icon from './Icon.svelte';
  import ZoneMark from './ZoneMark.svelte';
  import ChipFlow from './ChipFlow.svelte';
  import { tint } from '../lib/color';
  import { api } from '../lib/api';
  import type { TagCounts } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { selection } from '../lib/state/selection.svelte';
  import { tags } from '../lib/state/tags.svelte';
  import { toasts } from '../lib/state/toasts.svelte';

  let dialog = $state<HTMLDialogElement>();
  let text = $state('');
  let busy = $state(false);
  let ids = $state<string[]>([]);
  let counts = $state<TagCounts>({ total: 0, tags: [] });

  const lower = (s: string) => s.trim().toLowerCase();

  $effect(() => {
    if (tags.bulkOpen && !dialog?.open) {
      ids = [...selection.ids];
      text = '';
      void tags.refresh();
      void load();
      dialog?.showModal();
    } else if (!tags.bulkOpen && dialog?.open) dialog.close();
  });

  async function load(): Promise<void> {
    counts = await api.tagCounts(ids);
  }

  type Row = { name: string; color: string | null; zones: import('../lib/api/types').ZoneKind[]; count: number };
  /** Every tag that can be read, with how many of the chosen files carry it: on all first, then some, then none. */
  const rows = $derived.by((): Row[] => {
    const have = new Map(counts.tags.map((c) => [lower(c.name), c.count]));
    const q = lower(text).replace(/\s+/g, '_');
    return tags.all
      .filter((x) => lower(x.name).includes(q))
      .map((x) => ({ name: x.name, color: x.color, zones: x.zones, count: have.get(lower(x.name)) ?? 0 }))
      .sort((a, b) => b.count - a.count || a.name.localeCompare(b.name));
  });
  const exists = $derived(tags.all.some((x) => lower(x.name) === lower(text)));
  /** Files of a zone that is closed are not part of this: they cannot be read or changed. */
  const skipped = $derived(Math.max(0, ids.length - counts.total));

  const stateOf = (count: number): 'all' | 'some' | 'none' =>
    count === 0 ? 'none' : count >= counts.total ? 'all' : 'some';

  /** Gives the tag to every file that lacks it, or takes it off every file, remembering which were changed. */
  async function toggle(name: string, count: number): Promise<void> {
    if (busy || counts.total === 0) return;
    busy = true;
    try {
      if (stateOf(count) === 'all') {
        const changed = await api.tagHolders(ids, name, true);
        await tags.remove(ids, name);
        toasts.show(t('bulk.removed', { tag: name, count: changed.length }), {
          label: t('bulk.undo'),
          run: async () => {
            await tags.assign(changed, [name]);
            if (tags.bulkOpen) await load();
          },
        });
      } else {
        const changed = await api.tagHolders(ids, name, false);
        await tags.assign(ids, [name]);
        toasts.show(t('bulk.added', { tag: name, count: changed.length }), {
          label: t('bulk.undo'),
          run: async () => {
            await tags.remove(changed, name);
            if (tags.bulkOpen) await load();
          },
        });
      }
      await load();
    } finally {
      busy = false;
    }
  }

  async function create(): Promise<void> {
    const clean = text.trim();
    if (clean === '' || busy) return;
    const known = tags.all.find((x) => lower(x.name) === lower(clean));
    if (known) {
      const row = rows.find((r) => lower(r.name) === lower(clean));
      if (row && stateOf(row.count) !== 'all') await toggle(known.name, row.count);
    } else {
      busy = true;
      try {
        const changed = await api.tagHolders(ids, clean, false);
        await tags.assign(ids, [clean]);
        const name = tags.all.find((x) => lower(x.name) === lower(clean))?.name ?? clean;
        toasts.show(t('bulk.added', { tag: name, count: changed.length }), {
          label: t('bulk.undo'),
          run: async () => {
            await tags.remove(changed, name);
            if (tags.bulkOpen) await load();
          },
        });
        await load();
      } finally {
        busy = false;
      }
    }
    text = '';
  }
</script>

<dialog bind:this={dialog} class="dialog" aria-labelledby="bulk-title" onclose={() => (tags.bulkOpen = false)}>
  <header>
    <h2 id="bulk-title">{t('bulk.title', { count: ids.length })}</h2>
    <button class="btn icon ghost" type="button" aria-label={t('tags.manager.close')} onclick={() => dialog?.close()}>
      <Icon name="close" size={16} />
    </button>
  </header>

  <form
    class="add"
    onsubmit={(e) => {
      e.preventDefault();
      void create();
    }}
  >
    <input
      type="text"
      maxlength="64"
      autocomplete="off"
      placeholder={t('bulk.search')}
      aria-label={t('bulk.search')}
      bind:value={text}
    />
    {#if text.trim() !== '' && !exists}
      <button class="btn" type="submit" disabled={busy}>{t('bulk.create', { tag: text.trim() })}</button>
    {/if}
  </form>

  {#if skipped > 0}
    <p class="note" role="status">{t('bulk.skipped', { count: skipped })}</p>
  {/if}

  <div class="body">
    {#if rows.length === 0}
      <p class="empty">{t('detail.noMoreTags')}</p>
    {:else}
      <ChipFlow items={rows} key={(r) => r.name}>
        {#snippet chip(row)}
          {const state = $derived(stateOf(row.count))}
          <button
            type="button"
            class={['chip', state]}
            style={tint(row.color)}
            aria-pressed={state === 'all' ? 'true' : state === 'some' ? 'mixed' : 'false'}
            title={t(`bulk.${state}`, { count: row.count, total: counts.total })}
            disabled={busy}
            onclick={() => toggle(row.name, row.count)}
          >
            <span class="mark" aria-hidden="true">
              {#if state === 'all'}<Icon name="check" size={12} />{/if}
              {#if state === 'some'}<Icon name="minus" size={12} />{/if}
            </span>
            <span class="name">{row.name}</span>
            {#each row.zones as z (z)}<ZoneMark zone={z} size={10} />{/each}
            {#if state === 'some'}<span class="count">{row.count}/{counts.total}</span>{/if}
          </button>
        {/snippet}
      </ChipFlow>
    {/if}
  </div>
  <p class="hint">{t('bulk.hint')}</p>
</dialog>

<style>
  .dialog {
    width: min(640px, calc(100vw - 32px));
    max-height: min(80vh, 640px);
    padding: 16px 18px;
    color: var(--text);
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
  }
  .dialog[open] {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .dialog::backdrop {
    background: rgb(0 0 0 / 0.55);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  h2 {
    margin: 0;
    font-size: 18px;
  }
  .add {
    display: flex;
    gap: 8px;
  }
  .add input {
    flex: 1;
    min-width: 0;
    height: 32px;
    padding: 0 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius-s);
    background: var(--bg);
    color: var(--text);
    font: inherit;
    font-size: 13px;
  }
  .add input:focus {
    outline: none;
    border-color: var(--accent);
  }
  .body {
    min-height: 80px;
    overflow-y: auto;
  }
  .note,
  .hint,
  .empty {
    margin: 0;
    font-size: 12px;
    color: var(--text-3);
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 10px 0 6px;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--surface-2);
    color: var(--text-2);
    font: inherit;
    font-size: 13px;
    cursor: pointer;
    transition:
      background var(--m-micro) ease-out,
      border-color var(--m-micro) ease-out;
  }
  .chip:hover {
    color: var(--text);
    border-color: var(--text-3);
  }
  .mark {
    display: grid;
    place-items: center;
    width: 16px;
    height: 16px;
    border: 1px solid var(--text-3);
    border-radius: 4px;
    transition:
      background var(--m-micro) ease-out,
      border-color var(--m-micro) ease-out;
  }
  .all {
    color: var(--text);
    border-color: var(--success);
    background: color-mix(in srgb, var(--success) 16%, transparent);
  }
  .all .mark {
    border-color: var(--success);
    background: var(--success);
    color: var(--bg);
  }
  .some {
    color: var(--text);
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .some .mark {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--bg);
  }
  .count {
    font-size: 11px;
    color: var(--text-3);
    font-variant-numeric: tabular-nums;
  }
</style>
