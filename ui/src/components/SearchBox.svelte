<script lang="ts">
  import Icon from './Icon.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { library } from '../lib/state/library.svelte';

  const DEBOUNCE_MS = 150;
  let value = $state(library.text);
  let timer: ReturnType<typeof setTimeout> | undefined;

  // Follow outside resets (navigating clears the search).
  $effect(() => {
    if (library.text === '' && value.trim() !== '') value = '';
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
    bind:value
    oninput={onInput}
  />
</label>

<style>
  .search {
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
