<script lang="ts">
  /** How far the backup or restore is, with a way to stop it, and what went wrong with the last one. */
  import { t } from '../lib/i18n/index.svelte';
  import { formatCount } from '../lib/format';
  import { mError } from '../lib/motion/transitions';
  import { backup } from '../lib/state/backup.svelte';

  let { restore }: { restore: boolean } = $props();

  const SHOWN = 20;
  const progress = $derived(backup.progress?.restore === restore ? backup.progress : null);
  const failure = $derived(backup.failure?.restore === restore ? backup.failure : null);
  // The total is counted before the copy starts, so the last bytes may go a little over it.
  const percent = $derived(progress && progress.total > 0 ? Math.min(100, (progress.done / progress.total) * 100) : 0);
</script>

{#if progress}
  <div class="progress">
    <p aria-live="polite">{t(`backup.step.${progress.step}`)}</p>
    <div class="bar" role="progressbar" aria-label={t(`backup.step.${progress.step}`)} aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(percent)}>
      <span style:transform="scaleX({percent / 100})"></span>
    </div>
    <div class="foot">
      <small>{progress.step === 'copying' ? t('backup.wait') : ''}</small>
      <button class="btn" type="button" onclick={() => void backup.cancel()}>{t('backup.cancel')}</button>
    </div>
  </div>
{:else if failure}
  <div class="failure" role="alert" in:mError={{ gap: true }}>
    <p>{failure.text}</p>
    {#if failure.unread.length > 0}
      <p>{t('backup.unread')}</p>
      <ul>
        {#each failure.unread.slice(0, SHOWN) as name (name)}<li>{name}</li>{/each}
        {#if failure.unread.length > SHOWN}<li>{t('backup.unread.more', { count: formatCount(failure.unread.length - SHOWN) })}</li>{/if}
      </ul>
    {/if}
  </div>
{/if}

<style>
  .progress {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  p {
    margin: 0;
  }
  .bar {
    height: 6px;
    overflow: hidden;
    border-radius: 3px;
    background: var(--surface-3);
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
    transform-origin: left;
    transition: transform var(--m-view) linear;
  }
  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  small {
    color: var(--text-3);
  }
  .failure {
    color: var(--danger);
  }
  ul {
    max-height: 140px;
    margin: 6px 0 0;
    padding-left: 18px;
    overflow: auto;
    color: var(--text-2);
    font-size: 13px;
    overflow-wrap: anywhere;
  }
</style>
