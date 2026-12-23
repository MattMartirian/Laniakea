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
  /* The same pattern as the other Settings screens: title, description, then options in a card (scale set on .pane). */
  h3 {
    margin: 0 0 var(--gap-title);
    font-size: 17px;
    font-weight: 600;
  }
  .hint {
    margin: 0 0 var(--gap-desc);
    font-size: 12.5px;
    line-height: 1.45;
    color: var(--text-3);
  }
  fieldset {
    min-width: 0;
    margin: 0 0 var(--gap-block);
    padding: 0;
    border: 0;
  }
  legend {
    float: left;
    width: 100%;
    margin: 0 0 var(--gap-title);
    padding: 0;
    font-size: 14px;
    font-weight: 500;
  }
  legend + * {
    clear: both;
  }
  ul {
    margin: 0;
    padding: 0 var(--pad-card);
    list-style: none;
    border: 1px solid color-mix(in srgb, var(--border) 80%, transparent);
    border-radius: var(--radius-m);
    background: var(--surface-2);
  }
  li {
    display: grid;
    grid-template-columns: 1fr auto auto;
    align-items: center;
    gap: 8px;
    padding: 8px 0;
  }
  li + li {
    border-top: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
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
