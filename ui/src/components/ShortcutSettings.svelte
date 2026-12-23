<script lang="ts">
  /** Change the keyboard shortcuts of the viewers: a modifier and a key each, with conflicts refused. */
  import { t } from '../lib/i18n/index.svelte';
  import { SHORTCUTS, comboFromEvent, type ShortcutScope } from '../lib/shortcuts';
  import { shortcuts } from '../lib/state/shortcuts.svelte';

  const SCOPES: ShortcutScope[] = ['viewer', 'video'];

  /** The shortcut waiting for its new combination. */
  let recording = $state<string | null>(null);
  let error = $state<{ id: string; text: string } | null>(null);

  function start(id: string): void {
    recording = id;
    error = null;
  }

  function onKey(event: KeyboardEvent, id: string): void {
    if (recording !== id) return;
    // What is pressed here is the new combination, not a command for the window.
    event.preventDefault();
    event.stopPropagation();
    if (event.key === 'Escape') {
      recording = null;
      return;
    }
    const combo = comboFromEvent(event);
    if (combo === null) return;
    const result = shortcuts.set(id, combo);
    if (result.ok) {
      recording = null;
      error = null;
    } else if ('conflict' in result) {
      error = { id, text: t('settings.shortcuts.conflict', { action: t(`shortcut.${result.conflict}`) }) };
    } else {
      error = { id, text: t(`settings.shortcuts.${result.problem}`) };
    }
  }
</script>

<section aria-labelledby="shortcut-settings">
  <h3 id="shortcut-settings">{t('settings.shortcuts')}</h3>
  <p class="hint">{t('settings.shortcuts.hint')}</p>
  {#each SCOPES as scope (scope)}
    <fieldset>
      <legend>{t(`settings.shortcuts.scope.${scope}`)}</legend>
      <ul>
        {#each SHORTCUTS.filter((d) => d.scope === scope) as def (def.id)}
          <li>
            <span class="name">{t(`shortcut.${def.id}`)}</span>
            <button
              type="button"
              class={['btn combo', { listening: recording === def.id, custom: shortcuts.isCustom(def.id) }]}
              aria-label={t('settings.shortcuts.change', { action: t(`shortcut.${def.id}`), combo: shortcuts.label(def.id) })}
              onclick={() => start(def.id)}
              onkeydown={(e) => onKey(e, def.id)}
              onblur={() => recording === def.id && (recording = null)}
            >
              {recording === def.id ? t('settings.shortcuts.press') : shortcuts.label(def.id)}
            </button>
            <button
              type="button"
              class="btn ghost small"
              disabled={!shortcuts.isCustom(def.id)}
              aria-label={t('settings.shortcuts.resetOne', { action: t(`shortcut.${def.id}`) })}
              onclick={() => {
                shortcuts.reset(def.id);
                if (error?.id === def.id) error = null;
              }}
            >
              {t('settings.shortcuts.default')}
            </button>
            {#if error?.id === def.id}
              <p class="error" role="alert">{error.text}</p>
            {/if}
          </li>
        {/each}
      </ul>
    </fieldset>
  {/each}
  <p class="hint">{t('settings.shortcuts.fixed')}</p>
  <button type="button" class="btn ghost reset" onclick={() => { shortcuts.resetAll(); error = null; }}>
    {t('settings.shortcuts.resetAll')}
  </button>
</section>

<style>
  h3 {
    margin: 0 0 4px;
    font-size: 15px;
  }
  .hint {
    margin: 0 0 10px;
    color: var(--text-2);
  }
  fieldset {
    margin: 0 0 16px;
    padding: 4px 14px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
  }
  legend {
    padding: 0 6px;
    font-size: 13px;
    font-weight: 600;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: grid;
    grid-template-columns: 1fr auto auto;
    align-items: center;
    gap: 8px;
    padding: 5px 0;
  }
  li + li {
    border-top: 1px solid var(--border);
  }
  .combo {
    min-width: 128px;
    font-variant-numeric: tabular-nums;
    justify-content: center;
  }
  .combo.custom {
    color: var(--accent);
  }
  .combo.listening {
    outline: 2px solid var(--accent);
  }
  .small {
    height: 28px;
    color: var(--text-2);
  }
  .error {
    grid-column: 1 / -1;
    margin: 0;
    font-size: 12.5px;
    color: var(--danger);
  }
  .reset {
    height: 28px;
    color: var(--text-2);
  }
</style>
