<script lang="ts">
  /**
   * The marks of a video, in the details panel above the tags: number, name and time. A click on a mark goes to
   * that moment; the pencil (or a double click on the name) renames it; Enter keeps the name and Escape drops it.
   */
  import MarkPin from './MarkPin.svelte';
  import Icon from './Icon.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { shortcuts } from '../lib/state/shortcuts.svelte';
  import { formatDuration } from '../lib/format';
  import type { VideoMark } from '../lib/api/types';

  let {
    marks,
    onjump,
    onrename,
    onremove,
  }: {
    marks: VideoMark[];
    onjump: (mark: VideoMark) => void;
    onrename: (mark: VideoMark, name: string) => void;
    onremove: (mark: VideoMark) => void;
  } = $props();

  let editing = $state<number | null>(null);
  let draft = $state('');

  const shown = (mark: VideoMark, n: number) => mark.name || t('viewer.mark.default', { n });

  function edit(mark: VideoMark): void {
    editing = mark.id;
    draft = mark.name;
  }

  function finish(mark: VideoMark, keep: boolean): void {
    if (editing !== mark.id) return;
    editing = null;
    if (keep && draft.trim() !== mark.name) onrename(mark, draft);
  }

  function focusAndSelect(node: HTMLInputElement): void {
    node.focus();
    node.select();
  }
</script>

<h3 class="heading">{t('viewer.marks')}</h3>
{#if marks.length === 0}
  <p class="empty">{t('viewer.marks.empty', { key: shortcuts.label('mark') })}</p>
{:else}
  <ul class="marks">
    {#each marks as mark, i (mark.id)}
      {const n = $derived(i + 1)}
      {const time = $derived(formatDuration(mark.atMs))}
      <li class="mark">
        <button
          class="go"
          type="button"
          title={t('viewer.mark.goto', { name: shown(mark, n), time })}
          aria-label={t('viewer.mark.goto', { name: shown(mark, n), time })}
          onclick={() => onjump(mark)}
        >
          <MarkPin {n} size={22} />
        </button>
        {#if editing === mark.id}
          <input
            class="name"
            type="text"
            maxlength="120"
            aria-label={t('viewer.mark.name')}
            placeholder={t('viewer.mark.default', { n })}
            bind:value={draft}
            {@attach focusAndSelect}
            onblur={() => finish(mark, true)}
            onkeydown={(event) => {
              // Typing here must not reach the viewer's own keys (space plays, arrows move on).
              event.stopPropagation();
              if (event.key === 'Enter') finish(mark, true);
              else if (event.key === 'Escape') {
                event.preventDefault();
                finish(mark, false);
              }
            }}
          />
        {:else}
          <button class={['label', { unnamed: !mark.name }]} type="button" ondblclick={() => edit(mark)} onclick={() => onjump(mark)}>
            {shown(mark, n)}
          </button>
        {/if}
        <span class="when">{time}</span>
        <span class="tools">
          <button class="tool" type="button" title={t('viewer.mark.rename')} aria-label={t('viewer.mark.rename')} onclick={() => edit(mark)}>
            <Icon name="edit" size={14} />
          </button>
          <button class="tool" type="button" title={t('viewer.mark.delete')} aria-label={t('viewer.mark.delete')} onclick={() => onremove(mark)}>
            <Icon name="close" size={14} />
          </button>
        </span>
      </li>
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
  .marks {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .mark {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 32px;
    padding: 2px 4px;
    border-radius: var(--radius-s);
  }
  .mark:hover,
  .mark:focus-within {
    background: rgb(255 255 255 / 0.05);
  }
  button {
    font: inherit;
    color: inherit;
  }
  .go {
    display: grid;
    place-items: center;
    flex: none;
    width: 22px;
    padding: 0;
    border: 0;
    background: none;
    cursor: pointer;
  }
  .label {
    flex: 1;
    min-width: 0;
    padding: 4px 2px;
    border: 0;
    background: none;
    font-size: 13px;
    text-align: left;
    cursor: pointer;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .label.unnamed {
    color: var(--text-3);
  }
  .name {
    flex: 1;
    min-width: 0;
    padding: 4px 6px;
    border: 1px solid var(--accent);
    border-radius: 6px;
    background: rgb(255 255 255 / 0.06);
    font: inherit;
    font-size: 13px;
    color: inherit;
    outline: none;
  }
  .when {
    flex: none;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    color: var(--text-3);
  }
  /* The tools wait until the row is pointed at or has the focus, so the list stays calm. */
  .tools {
    display: flex;
    flex: none;
    gap: 0;
    opacity: 0;
    transition: opacity var(--m-micro) ease-out;
  }
  .mark:hover .tools,
  .mark:focus-within .tools {
    opacity: 1;
  }
  .tool {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: none;
    color: var(--text-3);
    cursor: pointer;
  }
  .tool:hover {
    color: var(--text);
    background: rgb(255 255 255 / 0.08);
  }
</style>
