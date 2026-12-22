<script lang="ts">
  import Icon from './Icon.svelte';
  import { tint } from '../lib/color';
  import { tags } from '../lib/state/tags.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { library } from '../lib/state/library.svelte';
  import { mRise } from '../lib/motion/transitions';
</script>

{#if library.tags.length > 0}
  <ul class="chips" aria-label={t('tags.active')}>
    {#each library.tags as filter (filter.tag)}
      <li class={['chip', { exclude: filter.exclude }]} style={filter.exclude ? undefined : tint(tags.colorOf(filter.tag))} transition:mRise>
        {#if filter.exclude}
          <span aria-hidden="true">−</span><span class="visually-hidden">{t('tags.excluded')}</span>
        {:else if filter.any}
          <span aria-hidden="true">|</span>
        {/if}
        <span>{filter.tag}</span>
        <button
          type="button"
          class="remove"
          aria-label={t('tags.remove', { tag: filter.tag })}
          onclick={() => library.removeTag(filter.tag)}
        >
          <Icon name="close" size={14} />
        </button>
      </li>
    {/each}
    <li>
      <button type="button" class="btn ghost clear" onclick={() => (library.tags = [])}>
        {t('tags.clear')}
      </button>
    </li>
  </ul>
{/if}

<style>
  .chips {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 28px;
    padding: 0 4px 0 10px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--accent) 18%, transparent);
    border: 1px solid color-mix(in srgb, var(--accent) 45%, transparent);
  }
  .chip.exclude {
    background: color-mix(in srgb, var(--danger) 14%, transparent);
    border-color: color-mix(in srgb, var(--danger) 45%, transparent);
  }
  .remove {
    display: inline-flex;
    padding: 3px;
    border: 0;
    border-radius: 999px;
    background: none;
    color: var(--text-2);
  }
  .remove:hover {
    background: var(--surface-3);
    color: var(--text);
  }
  .clear {
    height: 28px;
    color: var(--text-2);
  }
</style>
