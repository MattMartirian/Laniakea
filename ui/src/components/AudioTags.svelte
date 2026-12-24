<script lang="ts">
  /**
   * What a song says about itself: the few common tags it has (title, artist, album, year...) and how it is
   * encoded. A missing tag is not shown. "Show all metadata" lists every tag the file carries, and says so when
   * there is none. Read-only for now; the values come from the media worker, already cleaned.
   */
  import type { AudioInfo } from '../lib/api/types';
  import { t, hasKey } from '../lib/i18n/index.svelte';
  import { settings } from '../lib/state/settings.svelte';
  import Icon from './Icon.svelte';

  let { info }: { info: AudioInfo | null } = $props();

  let all = $state(false);

  const COMMON_ORDER = ['title', 'artist', 'album', 'album_artist', 'year', 'genre', 'track', 'disc'];

  const common = $derived(
    (info?.tags ?? [])
      .filter((tag) => tag.common)
      .sort((a, b) => COMMON_ORDER.indexOf(a.key) - COMMON_ORDER.indexOf(b.key)),
  );
  const others = $derived((info?.tags ?? []).filter((tag) => !tag.common));

  /** How it is encoded: only what the file told us. */
  const technical = $derived.by(() => {
    if (!info) return [];
    const rows: { key: string; value: string }[] = [];
    if (info.format) rows.push({ key: 'format', value: info.format.toUpperCase() });
    if (info.bitrateKbps) rows.push({ key: 'bitrate', value: `${info.bitrateKbps} kbps` });
    if (info.sampleRate) rows.push({ key: 'sampleRate', value: `${(info.sampleRate / 1000).toLocaleString(undefined, { maximumFractionDigits: 1 })} kHz` });
    if (info.channels) rows.push({ key: 'channels', value: String(info.channels) });
    if (info.bitDepth) rows.push({ key: 'bitDepth', value: `${info.bitDepth} bit` });
    return rows;
  });

  const nothing = $derived(info !== null && info.tags.length === 0 && technical.length === 0 && !info.hasCover);

  function tagLabel(key: string): string {
    return hasKey(`audio.tag.${key}`) ? t(`audio.tag.${key}`) : key;
  }
</script>

{#if info}
  <div class="head">
    <h3 class="heading">{t('audio.about')}</h3>
    <button
      type="button"
      class="hide"
      aria-pressed={settings.audioMeta}
      title={t(settings.audioMeta ? 'audio.meta.hide' : 'audio.meta.show')}
      aria-label={t(settings.audioMeta ? 'audio.meta.hide' : 'audio.meta.show')}
      onclick={() => settings.setAudioMeta(!settings.audioMeta)}
    >
      <Icon name={settings.audioMeta ? 'eye' : 'hidden'} size={16} />
    </button>
  </div>
  {#if settings.audioMeta}
  {#if common.length === 0 && !all}
    <p class="empty">{t('audio.noTags')}</p>
  {/if}
  <dl class="tags">
    {#each common as tag (tag.key)}
      <dt>{tagLabel(tag.key)}</dt>
      <dd>{tag.value}</dd>
    {/each}
    {#each technical as row (row.key)}
      <dt>{t(`audio.tech.${row.key}`)}</dt>
      <dd>{row.value}</dd>
    {/each}
    {#if all}
      {#each others as tag (tag.key)}
        <dt class="raw">{tagLabel(tag.key)}</dt>
        <dd>{tag.value}</dd>
      {/each}
    {/if}
  </dl>
  {#if all && nothing}
    <p class="empty">{t('audio.noData')}</p>
  {/if}
  <button type="button" class="toggle" aria-expanded={all} onclick={() => (all = !all)}>
    {all ? t('audio.hideAll') : t('audio.showAll')}
  </button>
  {/if}
{/if}

<style>
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: 16px 0 8px;
  }
  .hide {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border: 0;
    border-radius: var(--radius-s);
    background: none;
    color: var(--accent);
    cursor: pointer;
    transition: color var(--m-micro) ease-out, background var(--m-micro) ease-out;
  }
  .hide[aria-pressed='false'] {
    color: var(--text-3);
  }
  .hide:hover {
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .hide:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .heading {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-3);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .empty {
    margin: 0 0 8px;
    font-size: 13px;
    color: var(--text-3);
  }
  .tags {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 6px 12px;
    margin: 0 0 10px;
    font-size: 13px;
  }
  dt {
    color: var(--text-3);
  }
  dt.raw {
    overflow-wrap: anywhere;
  }
  dd {
    margin: 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .toggle {
    padding: 4px 0;
    border: 0;
    background: none;
    font: inherit;
    font-size: 13px;
    color: var(--accent);
    cursor: pointer;
  }
  .toggle:hover {
    text-decoration: underline;
  }
</style>
