<script lang="ts">
  import Icon from './Icon.svelte';
  import { api } from '../lib/api';
  import type { TagCount } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { formatCount } from '../lib/format';
  import { library } from '../lib/state/library.svelte';

  const MAX_SUGGESTIONS = 8;
  let value = $state('');
  let open = $state(false);
  let active = $state(0);
  let tags = $state<TagCount[]>([]);

  // Tags of the current folder and its subfolders only (GDD 7.1).
  $effect(() => {
    const id = library.currentId;
    void library.version;
    api.listTags(id).then(
      (list) => (tags = list),
      () => (tags = []),
    );
  });

  const exclude = $derived(value.startsWith('-'));
  const needle = $derived(value.replace(/^-/, '').trim().toLowerCase().replace(/\s+/g, '_'));
  const suggestions = $derived(
    tags
      .filter((x) => !library.tags.some((f) => f.tag === x.tag))
      .filter((x) => needle === '' || x.tag.includes(needle))
      .slice(0, MAX_SUGGESTIONS),
  );

  function choose(tag: string): void {
    library.addTag(tag, exclude);
    value = '';
    active = 0;
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === 'ArrowDown') {
      open = true;
      active = Math.min(active + 1, suggestions.length - 1);
    } else if (event.key === 'ArrowUp') {
      active = Math.max(active - 1, 0);
    } else if (event.key === 'Enter') {
      const pick = suggestions[active];
      if (open && pick) choose(pick.tag);
    } else if (event.key === 'Escape' && open) {
      open = false;
    } else {
      return;
    }
    event.preventDefault();
  }
</script>

<div class="tagfilter">
  <label class="field">
    <span class="visually-hidden">{t('tags.label')}</span>
    <Icon name="tag" />
    <input
      type="text"
      role="combobox"
      autocomplete="off"
      spellcheck="false"
      aria-autocomplete="list"
      aria-expanded={open && suggestions.length > 0}
      aria-controls="tag-suggestions"
      aria-activedescendant={open && suggestions[active] ? `tag-opt-${active}` : undefined}
      aria-describedby="tag-hint"
      placeholder={t('tags.placeholder')}
      bind:value
      oninput={() => {
        open = true;
        active = 0;
      }}
      onfocus={() => (open = true)}
      onblur={() => (open = false)}
      onkeydown={onKeydown}
    />
  </label>
  <span id="tag-hint" class="visually-hidden">{t('tags.hint')}</span>
  {#if open && suggestions.length > 0}
    <ul id="tag-suggestions" role="listbox" class="suggestions">
      {#each suggestions as s, i (s.tag)}
        <!-- mousedown keeps focus in the input; keyboard uses the arrows and Enter -->
        <li
          id={`tag-opt-${i}`}
          role="option"
          aria-selected={i === active}
          class={{ active: i === active }}
          onmousedown={(e) => {
            e.preventDefault();
            choose(s.tag);
          }}
        >
          <span class={['tag', { exclude }]}>{exclude ? '−' : ''}{s.tag}</span>
          <span class="count">{formatCount(s.count)}</span>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .tagfilter {
    position: relative;
  }
  .field {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 38px;
    padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    background: var(--surface-1);
    color: var(--text-3);
  }
  .field:focus-within {
    border-color: var(--accent);
  }
  input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    outline: none;
    color: var(--text);
  }
  input::placeholder {
    color: var(--text-3);
  }
  .suggestions {
    position: absolute;
    z-index: 20;
    top: calc(100% + 4px);
    left: 0;
    right: 0;
    margin: 0;
    padding: 4px;
    list-style: none;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.3);
  }
  li {
    display: flex;
    justify-content: space-between;
    padding: 6px 10px;
    border-radius: var(--radius-s);
    cursor: pointer;
  }
  li.active,
  li:hover {
    background: var(--surface-3);
  }
  .exclude {
    color: var(--danger);
  }
  .count {
    color: var(--text-3);
    font-variant-numeric: tabular-nums;
  }
</style>
