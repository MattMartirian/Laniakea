<script lang="ts">
  /** Choose which actions each right-click menu shows, and their order. */
  import Icon from './Icon.svelte';
  import Switch from './Switch.svelte';
  import { MENU_ACTIONS } from '../lib/menu-actions';
  import { t } from '../lib/i18n/index.svelte';
  import { MENU_TARGETS, menus } from '../lib/state/menus.svelte';

  function label(target: (typeof MENU_TARGETS)[number], id: string): string {
    const action = MENU_ACTIONS[target].find((a) => a.id === id);
    return action ? t(`menu.action.${action.id}`) : id;
  }
</script>

<section class="section" aria-labelledby="menu-settings">
  <h3 id="menu-settings">{t('settings.menus')}</h3>
  <p class="hint">{t('settings.menus.hint')}</p>
  {#each MENU_TARGETS as target (target)}
    <fieldset>
      <legend>{t(`menu.target.${target}`)}</legend>
      <ol>
        {#each menus.config[target] as entry, i (entry.id)}
          <li>
            <Switch flat label={label(target, entry.id)} checked={entry.enabled} onchange={() => menus.toggle(target, entry.id)}>
              {#snippet actions()}
            <button
              type="button"
              class="btn icon ghost"
              aria-label={t('settings.menus.up', { action: label(target, entry.id) })}
              disabled={i === 0}
              onclick={() => menus.move(target, entry.id, -1)}
            >
              <Icon name="up" size={14} />
            </button>
            <button
              type="button"
              class="btn icon ghost"
              aria-label={t('settings.menus.down', { action: label(target, entry.id) })}
              disabled={i === menus.config[target].length - 1}
              onclick={() => menus.move(target, entry.id, 1)}
            >
              <Icon name="down" size={14} />
            </button>
              {/snippet}
            </Switch>
          </li>
        {/each}
      </ol>
      <button type="button" class="btn ghost reset" onclick={() => menus.reset(target)}>
        {t('settings.menus.reset')}
      </button>
    </fieldset>
  {/each}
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
  ol {
    margin: 0;
    padding: 0 var(--pad-card);
    list-style: none;
    border: 1px solid color-mix(in srgb, var(--border) 80%, transparent);
    border-radius: var(--radius-m);
    background: var(--surface-2);
  }
  ol > :global(li + li) {
    border-top: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
  }
  .reset {
    height: 28px;
    margin-top: 4px;
    color: var(--text-2);
  }
</style>
