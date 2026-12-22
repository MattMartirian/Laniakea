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
  import { library } from '../lib/state/library.svelte';
  import { tags } from '../lib/state/tags.svelte';
  import { mPop } from '../lib/motion/transitions';

  let dialog = $state<HTMLDialogElement>();
  let editor = $state<TagColorEditor>();
  let fresh = $state('');
  let similar = $state<string[]>([]);
  let needle = $state('');
  let editing = $state<{ name: string; color: string | null } | null>(null);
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

  const shown = $derived(tags.all.filter((x) => x.name.toLowerCase().includes(needle.trim().toLowerCase().replace(/\s+/g, '_'))));

  async function create(force = false): Promise<void> {
    const name = fresh.trim();
    if (name === '') return;
    if (!force && !tags.all.some((x) => x.name.toLowerCase() === name.toLowerCase().replace(/\s+/g, '_'))) {
      similar = await tags.similar(name);
      if (similar.length > 0) return;
    }
    await api.createTag(name);
    fresh = '';
    similar = [];
    await tags.refresh();
  }

  function toggle(name: string): void {
    marked = marked.includes(name) ? marked.filter((m) => m !== name) : [...marked, name];
  }

  function edit(name: string, color: string | null): void {
    editing = { name, color };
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

  <input class="find" type="search" placeholder={t('tags.filter')} aria-label={t('tags.filter')} bind:value={needle} />

  {#if shown.length === 0}
    <p class="empty">{t('tags.none')}</p>
  {:else}
    <ul>
      {#each shown as tag (tag.name)}
        {const gone = $derived(marked.includes(tag.name))}
        <li>
          <span
            class={['chip', { gone, colored: !!tag.color }]}
            style:--c={tag.color ?? 'transparent'}
            transition:mPop
          >
            {#if tag.color}<span class="dot" style:background={tag.color}></span>{/if}
            <span class="name">{tag.name}</span>
            <span class="count">{formatCount(tag.count)}</span>
            <button
              class="act"
              type="button"
              disabled={gone}
              aria-label={t('tags.manager.rename', { tag: tag.name })}
              title={t('tags.manager.rename', { tag: tag.name })}
              onclick={() => edit(tag.name, tag.color)}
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
  {#if marked.length > 0}
    <p class="note" role="status">{t('tags.manager.pending', { count: marked.length })}</p>
  {/if}
</dialog>

{#if editing}
  <TagColorEditor
    bind:this={editor}
    name={editing.name}
    color={editing.color}
    onSave={(to, color) => saveEdit(editing!.name, to, color)}
    onClose={() => (editing = null)}
  />
{/if}

<style>
  .dialog {
    width: min(520px, calc(100vw - 32px));
    max-height: min(80vh, 640px);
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
  ul {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    max-height: 46vh;
    margin: 0;
    padding: 2px;
    overflow-y: auto;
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
  .chip.colored {
    border-color: color-mix(in srgb, var(--c) 55%, transparent);
    background: color-mix(in srgb, var(--c) 16%, var(--surface-2));
  }
  .chip.gone {
    opacity: 0.55;
    border: 1px dashed var(--text-3);
    background: transparent;
  }
  .chip.gone .name {
    text-decoration: line-through;
  }
  .dot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    box-shadow: 0 0 0 1px rgb(255 255 255 / 0.25);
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
