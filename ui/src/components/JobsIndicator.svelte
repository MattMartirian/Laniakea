<script lang="ts">
  /**
   * Header icon for background jobs, like a browser's downloads button: a
   * count of running jobs and a ring with the share done. It turns green
   * with a check when they end, then rests. It cannot be turned off.
   */
  import Icon from './Icon.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { jobs } from '../lib/state/jobs.svelte';
  import { notices } from '../lib/state/notices.svelte';
  import { tags } from '../lib/state/tags.svelte';
  import { toasts } from '../lib/state/toasts.svelte';

  let { ghost = false }: { ghost?: boolean } = $props();

  const RADIUS = 10;
  const LENGTH = 2 * Math.PI * RADIUS;

  const count = $derived(jobs.running.length);
  const phase = $derived(count > 0 ? 'running' : jobs.justFinished ? 'done' : 'rest');
  const shown = $derived(phase === 'rest' ? 0 : phase === 'done' ? 1 : jobs.progress);
  const percent = $derived(Math.round(shown * 100));
  const label = $derived(
    phase === 'running'
      ? t('jobs.indicator.running', { count, percent })
      : phase === 'done'
        ? t('jobs.indicator.done')
        : t('jobs.indicator.rest'),
  );

  function onclick(): void {
    if (jobs.visible.length === 0 && notices.list.length === 0 && tags.pending.length === 0) toasts.show(t('jobs.none'));
    else jobs.peek = !jobs.peek;
  }
</script>

<button class={["btn icon jobs", phase, { ghost }]} type="button" aria-label={label} title={label} {onclick}>
  <svg class="ring" viewBox="0 0 24 24" aria-hidden="true">
    <circle class="track" cx="12" cy="12" r={RADIUS} />
    <circle
      class="bar"
      cx="12"
      cy="12"
      r={RADIUS}
      stroke-dasharray={LENGTH}
      stroke-dashoffset={LENGTH * (1 - shown)}
    />
  </svg>
  <span class="glyph"><Icon name={phase === 'done' ? 'check' : 'tasks'} size={14} /></span>
  {#if phase === 'running'}
    <span class="badge" aria-hidden="true">{count}</span>
  {:else if notices.list.length > 0 || tags.pending.length > 0}
    <span class="dot" aria-hidden="true"></span>
  {/if}
</button>

<style>
  .jobs {
    position: relative;
  }
  .ring {
    position: absolute;
    inset: 50% auto auto 50%;
    width: 26px;
    height: 26px;
    translate: -50% -50%;
    rotate: -90deg;
    fill: none;
    stroke-width: 2;
  }
  .track {
    stroke: var(--border);
  }
  .bar {
    stroke: var(--accent);
    stroke-linecap: round;
    transition:
      stroke-dashoffset var(--m-view) ease-out,
      stroke var(--m-micro) ease-out;
  }
  .rest .bar {
    stroke: transparent;
  }
  .done {
    color: var(--success);
  }
  .done .bar {
    stroke: var(--success);
  }
  .glyph {
    display: grid;
    place-items: center;
  }
  .rest .glyph {
    color: var(--text-3);
  }
  .dot {
    position: absolute;
    top: 3px;
    right: 3px;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 0 2px var(--surface-1);
  }
  .badge {
    position: absolute;
    top: -3px;
    right: -3px;
    min-width: 16px;
    height: 16px;
    padding: 0 4px;
    border-radius: 8px;
    font-size: 11px;
    font-weight: 700;
    line-height: 16px;
    text-align: center;
    color: var(--accent-text);
    background: var(--accent);
  }
</style>
