<script lang="ts">
  /**
   * Create, review, rename, colour and delete tags. It lists only tags this session can read, so a
   * locked zone's tags are not here at all. A rename onto an existing name joins the two tags.
   * Deleting is undoable until the manager closes: the chip turns dotted and can be brought back.
   */
  import Icon from './Icon.svelte';
  import TagColorEditor from './TagColorEditor.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { formatCount } from '../lib/format';
  import { api } from '../lib/api';
  import type { TagInfo, ZoneKind } from '../lib/api/types';
  import { library } from '../lib/state/library.svelte';
  import { tags } from '../lib/state/tags.svelte';
  import { mCollapse, mFade, mPop } from '../lib/motion/transitions';
  import Switch from './Switch.svelte';
  import ZoneMark from './ZoneMark.svelte';
  import { tint } from '../lib/color';
  import { dragChip } from '../lib/chip-drag';
  import { toasts } from '../lib/state/toasts.svelte';

  let dialog = $state<HTMLDialogElement>();
  let editor = $state<TagColorEditor>();
  let fresh = $state('');
  let similar = $state<string[]>([]);
  let needle = $state('');
  let editing = $state<{ name: string; color: string | null; zones: ZoneKind[] } | null>(null);
  /** Tags the user threw away; they go for real when the manager closes. */
  let marked = $state<string[]>([]);

  // The dialog opens and closes with the state, so any panel can ask for it.
  $effect(() => {
    if (tags.managerOpen && !dialog?.open) {
      marked = [];
      void tags.refresh();
      dialog?.showModal();
    } else if (!tags.managerOpen && dialog?.open) dialog.close();
  });

  const GROUPED_KEY = 'laniakea.tagGrouped';
  /** One switch for the whole list: off keeps the tags loose in a single list, on groups them by zone. */
  let grouped = $state(localStorage.getItem(GROUPED_KEY) === '1');
  function setGrouped(on: boolean): void {
    grouped = on;
    localStorage.setItem(GROUPED_KEY, on ? '1' : '0');
  }

  /** The sections the user folded away. */
  let folded = $state<ZoneKind[]>([]);
  const fold = (zone: ZoneKind): void => {
    folded = folded.includes(zone) ? folded.filter((z) => z !== zone) : [...folded, zone];
  };

  const shown = $derived(tags.all.filter((x) => x.name.toLowerCase().includes(needle.trim().toLowerCase().replace(/\s+/g, '_'))));

  /** One section per zone: the tags the zone holds, none for a locked zone. A tag in several zones is in each. */
  const sections = $derived(
    tags.zoneStates.map(({ zone, locked }) => ({
      zone,
      locked,
      list: locked ? [] : shown.filter((x) => x.zones.includes(zone)),
    })),
  );

  async function create(force = false): Promise<void> {
    const name = fresh.trim();
    if (name === '') return;
    if (!force && !tags.all.some((x) => x.name.toLowerCase() === name.toLowerCase().replace(/\s+/g, '_'))) {
      similar = await tags.similar(name);
      if (similar.length > 0) return;
    }
    // A new tag starts in the zone the user is in: Public at the root and in Public, Private inside Private, and so on.
    const zone = library.current?.zone ?? 'public';
    if (zone === 'public') await api.createTag(name);
    else await api.setTagZone(name, zone, true);
    fresh = '';
    similar = [];
    await tags.refresh();
  }

  /** Dragging a chip onto a zone adds the tag to that zone, the same as switching the zone on in its edit dialog. */
  function pickUp(event: PointerEvent, tag: TagInfo): void {
    if ((event.target as Element).closest('button')) return;
    dragChip(event, event.currentTarget as HTMLElement, {
      decide: (zone) => {
        const state = tags.zoneStates.find((z) => z.zone === zone);
        if (!state || state.locked) return 'locked';
        return tag.zones.includes(zone as ZoneKind) ? 'already' : 'ok';
      },
      drop: async (zone) => {
        await api.setTagZone(tag.name, zone as ZoneKind, true);
        await tags.refresh();
      },
      refuse: (kind) => toasts.show(kind === 'locked' ? t('tags.edit.zoneLocked') : t('tags.drag.already', { tag: tag.name })),
    });
  }

  function toggle(name: string): void {
    marked = marked.includes(name) ? marked.filter((m) => m !== name) : [...marked, name];
  }

  function edit(name: string, color: string | null, zones: ZoneKind[]): void {
    editing = { name, color, zones };
    queueMicrotask(() => editor?.open());
  }

  async function saveEdit(from: string, to: string, color: string | null): Promise<void> {
    let name = from;
    if (to !== from) {
      await tags.rename(from, to);
      // A filter on the old name would now match nothing.
      library.removeTag(from);
      name = to;
    }
    await api.setTagColor(name, color);
    await tags.refresh();
  }

  /** Leaving the manager is what deletes the tags that were thrown away. */
  async function onClose(): Promise<void> {
    tags.managerOpen = false;
    const doomed = marked;
    marked = [];
    for (const name of doomed) {
      await tags.delete(name);
      library.removeTag(name);
    }
  }
</script>

<dialog bind:this={dialog} class="dialog" aria-labelledby="tag-manager-title" onclose={onClose}>
  <header>
    <h2 id="tag-manager-title">{t('tags.manager.title')}</h2>
    <button class="btn icon ghost" type="button" aria-label={t('tags.manager.close')} onclick={() => dialog?.close()}>
      <Icon name="close" size={16} />
    </button>
  </header>

  <form
    class="create"
    onsubmit={(e) => {
      e.preventDefault();
      void create();
    }}
  >
    <input
      type="text"
      maxlength="64"
      placeholder={t('tags.manager.new')}
      aria-label={t('tags.manager.new')}
      autocomplete="off"
      bind:value={fresh}
      oninput={() => (similar = [])}
    />
    <button class="btn" type="submit" disabled={fresh.trim() === ''}>{t('tags.manager.create')}</button>
  </form>
  {#if similar.length > 0}
    <p class="near" role="status">
      {t('detail.didYouMean')}
      {#each similar as name (name)}
        <button type="button" class="link" onclick={() => { fresh = ''; similar = []; needle = name; }}>{name}</button>
      {/each}
      <button type="button" class="link" onclick={() => create(true)}>{t('detail.keepMine', { tag: fresh.trim() })}</button>
    </p>
  {/if}

  <div class="filter">
    <input
      class="find"
      type="search"
      placeholder={t('tags.filter')}
      aria-label={t('tags.filter')}
      bind:value={needle}
    />
    <Switch bare label={t('tags.manager.group')} checked={grouped} onchange={setGrouped} />
  </div>

  {#if !grouped}
    <div class="sections flat" in:mFade>
      {#if shown.length === 0}
        <p class="empty">{t('tags.none')}</p>
      {:else}
        <ul>
          {#each shown as tag (tag.name)}
            {const gone = $derived(marked.includes(tag.name))}
            <li>
              <span class={['chip', { gone }]} style={gone ? undefined : tint(tag.color)}>
                <span class="name">{tag.name}</span>
                <span class="count">{formatCount(tag.count)}</span>
                <span class="marks">
                  {#each tag.zones as z (z)}<ZoneMark zone={z} />{/each}
                </span>
                <button
                  class="act"
                  type="button"
                  disabled={gone}
                  aria-label={t('tags.manager.rename', { tag: tag.name })}
                  title={t('tags.manager.rename', { tag: tag.name })}
                  onclick={() => edit(tag.name, tag.color, tag.zones)}
                >
                  <Icon name="edit" size={13} />
                </button>
                <button
                  class="act"
                  type="button"
                  aria-label={t(gone ? 'tags.manager.restore' : 'tags.manager.deleteTag', { tag: tag.name })}
                  title={t(gone ? 'tags.manager.restore' : 'tags.manager.deleteTag', { tag: tag.name })}
                  onclick={() => toggle(tag.name)}
                >
                  <Icon name={gone ? 'undo' : 'trash'} size={13} />
                </button>
              </span>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  {:else}
  <div class="sections" in:mFade>
    {#each sections as { zone, locked, list } (zone)}
      {const open = $derived(!locked && !folded.includes(zone))}
      <section class={['zone', { dim: locked }]} data-drop-zone={zone}>
        <header class="zone-head">
          <button class="fold" type="button" aria-expanded={open} disabled={locked} onclick={() => fold(zone)}>
            <span class={['caret', { open }]}><Icon name="chevron" size={14} /></span>
            <ZoneMark {zone} size={14} />
            <span class="zone-name">{t(`zone.${zone}`)}</span>
            {#if !locked}<span class="count">{formatCount(list.length)}</span>{/if}
          </button>
        </header>
        {#if locked}
          <p class="note">{t('tags.edit.zoneLocked')}</p>
        {:else if open}
          <div class="body" transition:mCollapse>
            {#if list.length === 0}
              <p class="empty">{t('tags.none')}</p>
            {:else}
              <ul>
                {#each list as tag (tag.name)}
                  {const gone = $derived(marked.includes(tag.name))}
                  <li>
                    <span class={['chip', 'drag', { gone }]} style={gone ? undefined : tint(tag.color)} onpointerdown={(e) => pickUp(e, tag)} role="group" aria-label={tag.name}>
                      <span class="name">{tag.name}</span>
                      <span class="count">{formatCount(tag.count)}</span>
                      {#if tag.zones.length > 1}
                        <span class="marks">
                          {#each tag.zones as z (z)}<ZoneMark zone={z} />{/each}
                        </span>
                      {/if}
                      <button
                        class="act"
                        type="button"
                        disabled={gone}
                        aria-label={t('tags.manager.rename', { tag: tag.name })}
                        title={t('tags.manager.rename', { tag: tag.name })}
                        onclick={() => edit(tag.name, tag.color, tag.zones)}
                      >
                        <Icon name="edit" size={13} />
                      </button>
                      <button
                        class="act"
                        type="button"
                        aria-label={t(gone ? 'tags.manager.restore' : 'tags.manager.deleteTag', { tag: tag.name })}
                        title={t(gone ? 'tags.manager.restore' : 'tags.manager.deleteTag', { tag: tag.name })}
                        onclick={() => toggle(tag.name)}
                      >
                        <Icon name={gone ? 'undo' : 'trash'} size={13} />
                      </button>
                    </span>
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
        {/if}
      </section>
    {/each}
  </div>
  {/if}
  {#if marked.length > 0}
    <p class="note" role="status">{t('tags.manager.pending', { count: marked.length })}</p>
  {/if}
</dialog>

{#if editing}
  <TagColorEditor
    bind:this={editor}
    name={editing.name}
    color={editing.color}
    zones={editing.zones}
    onSave={(to, color) => saveEdit(editing!.name, to, color)}
    onClose={() => (editing = null)}
  />
{/if}

<style>
  .dialog {
    width: min(1080px, calc(100vw - 32px));
    max-height: min(86vh, 700px);
    padding: 16px 18px;
    color: var(--text);
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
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
  .create {
    display: flex;
    gap: 8px;
    margin: 12px 0 6px;
  }
  input[type='text'],
  input[type='search'] {
    padding: 6px 9px;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    font-size: 13px;
  }
  .create input,
  .find {
    flex: 1;
    width: 100%;
  }
  .find {
    margin: 6px 0 8px;
  }
  .near {
    margin: 0 0 6px;
    font-size: 12px;
    color: var(--text-3);
  }
  .link {
    padding: 0 4px;
    border: 0;
    background: none;
    color: var(--accent);
    font: inherit;
    cursor: pointer;
  }
  /* A chip in a zone section can be picked up: the hand shows it, and its text is not for selecting. */
  .chip.drag {
    cursor: grab;
    user-select: none;
  }
  .chip.drag .act {
    cursor: pointer;
  }
  .sections {
    display: flex;
    flex-direction: column;
    gap: 10px;
    max-height: min(60vh, 480px);
    overflow-y: auto;
    /* Room on every side, so the first section's top border and the drop outline are never cut by the scroll area. */
    padding: 3px 4px 3px 3px;
  }
  .zone {
    padding: 8px 10px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    background: var(--surface-2);
  }
  .zone.dim {
    opacity: 0.7;
  }
  .zone-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .fold {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    padding: 4px;
    border: 0;
    border-radius: var(--radius-s);
    background: none;
    color: var(--text);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }
  .fold:disabled {
    cursor: default;
    color: var(--text-3);
  }
  .caret {
    display: inline-flex;
    transition: rotate var(--m-micro) ease-out;
  }
  .caret.open {
    rotate: 90deg;
  }
  .body {
    padding-top: 8px;
    /* The margin of its last line stays inside, as it does while the height animates (overflow hidden): otherwise it
       would pop out when the animation ends and the section would jump by that much. */
    display: flow-root;
  }
  .filter {
    display: flex;
    align-items: center;
    gap: 16px;
    margin: 6px 0 8px;
  }
  .filter .find {
    margin: 0;
  }
  .sections.flat {
    gap: 0;
  }
  .marks {
    display: inline-flex;
    gap: 3px;
  }
  ul {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 2px;
    list-style: none;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 4px 6px 4px 11px;
    font-size: 13px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--surface-2);
    transition:
      opacity var(--m-micro) ease-out,
      background var(--m-micro) ease-out;
  }
  .chip.gone {
    opacity: 0.55;
    border: 1px dashed var(--text-3);
    background: transparent;
  }
  .chip.gone .name {
    text-decoration: line-through;
  }
  .name {
    max-width: 180px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    font-size: 11px;
    color: var(--text-3);
    font-variant-numeric: tabular-nums;
  }
  .act + .act {
    margin-left: -5px;
  }
  .act {
    display: grid;
    place-items: center;
    padding: 4px;
    border: 0;
    border-radius: 50%;
    background: none;
    color: var(--text-3);
    cursor: pointer;
  }
  .act:hover:not(:disabled) {
    background: var(--surface-3);
    color: var(--text);
  }
  .act:disabled {
    opacity: 0.35;
    cursor: default;
  }
  .note {
    margin: 10px 0 0;
    font-size: 12px;
    color: var(--text-3);
  }
  .empty {
    color: var(--text-3);
    font-size: 13px;
  }
</style>
