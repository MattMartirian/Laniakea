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
  ol {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .reset {
    height: 28px;
    margin-top: 4px;
    color: var(--text-2);
  }
</style>
