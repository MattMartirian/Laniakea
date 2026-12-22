<script lang="ts">
  /**
   * The tags of one file, editable where the file is: type a name and press Enter. A name that does
   * not exist yet is made on the spot; one that looks like a mistyped existing tag is offered first.
   * A tag click filters by it.
   */
  import Icon from './Icon.svelte';
  import TagDot from './TagDot.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { library } from '../lib/state/library.svelte';
  import { tags } from '../lib/state/tags.svelte';
  import { mPop } from '../lib/motion/transitions';

  let { id, current }: { id: string; current: string[] } = $props();

  let shown = $state<string[]>([]);
  let text = $state('');
  let similar = $state<string[]>([]);
  let busy = $state(false);

  // The file changed (another one was picked, or the list reloaded).
  $effect(() => {
    shown = [...current];
    similar = [];
  });
  $effect(() => {
    void tags.refresh();
  });

  const lower = (s: string) => s.trim().toLowerCase();
  const matches = $derived.by(() => {
    const q = lower(text);
    if (q === '') return [];
    return tags.all.filter((x) => lower(x.name).includes(q) && !shown.some((s) => lower(s) === lower(x.name))).slice(0, 6);
  });
  const exists = $derived(tags.all.some((x) => lower(x.name) === lower(text)));

  async function add(name: string): Promise<void> {
    const clean = name.trim();
    if (clean === '' || shown.some((s) => lower(s) === lower(clean)) || busy) return;
    busy = true;
    try {
      await tags.assign([id], [clean]);
      shown = [...shown, tags.all.find((x) => lower(x.name) === lower(clean))?.name ?? clean];
      text = '';
      similar = [];
    } finally {
      busy = false;
    }
  }

  async function submit(): Promise<void> {
    const clean = text.trim();
    if (clean === '') return;
    // A new name close to an existing tag: ask once before making it. Enter again keeps the new one.
    if (!exists && similar.length === 0) {
      const near = (await tags.similar(clean)).filter((n) => !shown.includes(n));
      if (near.length > 0) {
        similar = near;
        return;
      }
    }
    await add(clean);
  }

  async function drop(tag: string): Promise<void> {
    shown = shown.filter((s) => s !== tag);
    await tags.remove([id], tag);
  }
</script>

<h3 class="heading">{t('detail.tags')}</h3>
{#if shown.length === 0}
  <p class="empty">{t('detail.noTags')}</p>
{:else}
  <ul class="tags">
    {#each shown as tag (tag)}
      <li class="chip" transition:mPop>
        <button type="button" class="tag" title={t('detail.filterBy', { tag })} onclick={() => library.addTag(tag)}>
          <TagDot name={tag} />
          {tag}
        </button>
        <button type="button" class="x" aria-label={t('detail.removeTag', { tag })} onclick={() => drop(tag)}>
          <Icon name="close" size={12} />
        </button>
      </li>
    {/each}
  </ul>
{/if}

<form
  class="add"
  onsubmit={(e) => {
    e.preventDefault();
    void submit();
  }}
>
  <input
    type="text"
    maxlength="64"
    placeholder={t('detail.addTag')}
    aria-label={t('detail.addTag')}
    autocomplete="off"
    bind:value={text}
    oninput={() => (similar = [])}
  />
</form>
{#if similar.length > 0}
  <div class="near" role="status">
    <span>{t('detail.didYouMean')}</span>
    {#each similar as name (name)}
      <button type="button" class="suggest" onclick={() => add(name)}>{name}</button>
    {/each}
    <button type="button" class="suggest keep" onclick={() => add(text)}>{t('detail.keepMine', { tag: text.trim() })}</button>
  </div>
{:else if matches.length > 0}
  <ul class="matches">
    {#each matches as match (match.name)}
      <li><button type="button" class="suggest" onclick={() => add(match.name)}>{match.name}</button></li>
    {/each}
  </ul>
{/if}

<style>
  .heading {
    margin: 16px 0 8px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-3);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .empty {
    margin: 0;
    font-size: 13px;
    color: var(--text-3);
  }
  .tags,
  .matches {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--surface-2);
  }
  .tag {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 4px 3px 9px;
    border: 0;
    background: none;
    color: var(--text-2);
    font-size: 12px;
    cursor: pointer;
  }
  .x {
    display: grid;
    place-items: center;
    padding: 4px 6px 4px 2px;
    border: 0;
    background: none;
    color: var(--text-3);
    cursor: pointer;
  }
  .chip:hover {
    border-color: var(--accent);
  }
  .chip:hover .tag {
    color: var(--text);
  }
  .x:hover {
    color: var(--danger, #e5484d);
  }
  .add {
    margin-top: 10px;
  }
  .add input {
    width: 100%;
    padding: 6px 9px;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    background: var(--surface-1);
    color: var(--text);
    font: inherit;
    font-size: 13px;
  }
  .near,
  .matches {
    margin-top: 8px;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--text-3);
  }
  .suggest {
    padding: 2px 9px;
    border: 1px dashed var(--border);
    border-radius: 999px;
    background: none;
    color: var(--text-2);
    font-size: 12px;
    cursor: pointer;
  }
  .suggest:hover {
    border-color: var(--accent);
    color: var(--text);
  }
</style>
