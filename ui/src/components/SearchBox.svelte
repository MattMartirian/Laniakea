<script lang="ts">
  import { untrack } from 'svelte';
  import Icon from './Icon.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { library } from '../lib/state/library.svelte';

  const DEBOUNCE_MS = 150;
  let value = $state(library.text);
  let timer: ReturnType<typeof setTimeout> | undefined;

  let input = $state<HTMLInputElement>();

  // Follow outside changes (navigating clears it, a saved search sets it)
  // unless the person is typing here, where the debounce owns the value.
  $effect(() => {
    const outside = library.text;
    untrack(() => {
      if (document.activeElement !== input && outside !== value) value = outside;
    });
  });

  function onInput(): void {
    clearTimeout(timer);
    timer = setTimeout(() => (library.text = value), DEBOUNCE_MS);
  }
</script>

<label class="search">
  <span class="visually-hidden">{t('search.label')}</span>
  <Icon name="search" />
  <input
    id="search-input"
    type="search"
    autocomplete="off"
    spellcheck="false"
    placeholder={t('search.placeholder')}
    aria-keyshortcuts="/"
    bind:this={input}
    bind:value
    oninput={onInput}
  />
</label>

<style>
  .search {
    max-width: 280px;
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
  .search:focus-within {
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
</style>
