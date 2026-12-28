<script lang="ts">
  /**
   * Asks, in the "ask" mode, whether a zone that was locked should follow a tag rename made elsewhere. Each
   * line has its own answer, and a line is not asked again once answered.
   */
  import { t } from '../lib/i18n/index.svelte';
  import { errorText, zoneLabel } from '../lib/library-actions';
  import { library } from '../lib/state/library.svelte';
  import { tagSync } from '../lib/state/tagsync.svelte';
  import { toasts } from '../lib/state/toasts.svelte';

  let dialog = $state<HTMLDialogElement>();
  let busy = $state(false);

  // Look again whenever a zone opens or closes, or the mode changes.
  $effect(() => {
    void library.version;
    void tagSync.mode;
    void tagSync.refreshPending().catch(() => undefined);
  });

  $effect(() => {
    if (!dialog) return;
    if (tagSync.pending.length > 0 && !dialog.open) dialog.showModal();
    if (tagSync.pending.length === 0 && dialog.open) dialog.close();
  });

  async function answer(item: (typeof tagSync.pending)[number], join: boolean): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      await tagSync.resolve(item, join);
      if (join) await library.refresh();
    } catch (err) {
      toasts.show(errorText(err));
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={dialog} class="panel-dialog" aria-labelledby="tagsync-title">
  <h2 id="tagsync-title">{t('tagsync.title')}</h2>
  <p>{t('tagsync.body')}</p>
  <ul class="list">
    {#each tagSync.pending as item (`${item.zone}:${item.id}`)}
      <li>
        <span class="what">
          {t('tagsync.line', { zone: zoneLabel(item.zone), old: item.old, new: item.new })}
        </span>
        <span class="buttons">
          <button class="btn primary" type="button" disabled={busy} onclick={() => answer(item, true)}>{t('tagsync.join')}</button>
          <button class="btn" type="button" disabled={busy} onclick={() => answer(item, false)}>{t('tagsync.apart')}</button>
        </span>
      </li>
    {/each}
  </ul>
</dialog>

<style>
  .list {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 0;
    border-top: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
  }
  .what {
    color: var(--text);
  }
  .buttons {
    display: flex;
    gap: 8px;
  }
</style>
