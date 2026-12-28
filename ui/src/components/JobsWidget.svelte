<script lang="ts">
  /**
   * Pop-up that slides in from the right while imports, deletes, exports, moves and changes of a folder's password run, with
   * a bar per job and the buttons to pause it and cancel it. A finished job says where its files went and leaves after
   * a few seconds. Settings can turn it off; the header icon always stays.
   */
  import Icon, { type IconName } from './Icon.svelte';
  import type { JobKind } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';
  import { mRise, mSlide } from '../lib/motion/transitions';
  import { jobs, processed, type TrackedJob } from '../lib/state/jobs.svelte';
  import { notices } from '../lib/state/notices.svelte';
  import { tags } from '../lib/state/tags.svelte';
  import { settings } from '../lib/state/settings.svelte';

  // The tasks button shows everything that waits, old notices included; on its own only fresh ones pop up.
  const waiting = $derived(jobs.peek ? notices.list : notices.list.filter((n) => n.popup));
  const orphans = $derived(tags.pending.length > 0 && (jobs.peek || tags.pendingPopup));
  let review = $state(false);
  $effect(() => {
    if (tags.pending.length === 0) review = false;
  });
  const open = $derived(waiting.length > 0 || orphans || (jobs.visible.length > 0 && (settings.showJobsPopup || jobs.peek)));

  $effect(() => {
    if (jobs.visible.length === 0 && notices.list.length === 0 && tags.pending.length === 0) jobs.peek = false;
  });

  $effect(() => {
    if (!open) jobs.popupHeight = 0;
  });

  /**
   * The X on a question never decides it, so nothing is lost or deleted by closing it. In the popup it
   * sends the question to the tasks list, where it keeps waiting; in the tasks list it only hides the list.
   */
  function later(postpone: () => void): void {
    if (jobs.peek) jobs.peek = false;
    else postpone();
  }

  function title(job: TrackedJob): string {
    const vars = { name: job.subject, folder: job.folderLabel, count: job.total };
    if (!job.finished) return t(job.cancelling ? 'jobs.cancelling' : job.paused ? 'jobs.paused' : `jobs.${job.kind}.running`, vars);
    if (job.problem === 'cancelled') return t('jobs.cancelled', vars);
    if (job.done === 0 && job.total > 0) return t(`jobs.${job.kind}.none`, vars);
    return t(`jobs.${job.kind}.done`, vars);
  }

  const ICONS: Record<JobKind, IconName> = { import: 'upload', delete: 'trash', export: 'download', move: 'move', protect: 'lock', unprotect: 'unlock' };

  function share(job: TrackedJob): number {
    return job.total === 0 ? 1 : processed(job) / job.total;
  }

  function notes(job: TrackedJob): string[] {
    const out: string[] = [];
    if (job.finished && job.problem === 'cancelled') {
      out.push(job.done > 0 ? t('jobs.cancelled.some', { count: job.done, total: job.total }) : t('jobs.cancelled.nothing'));
    }
    if (job.paused && job.zone !== 'public') out.push(t('jobs.paused.lock'));
    if (job.skipped > 0) out.push(t('jobs.skipped', { count: job.skipped }));
    if (job.failed > 0) out.push(t(`jobs.${job.kind}.failed`, { count: job.failed }));
    if (job.kept > 0) out.push(t(job.kind === 'protect' ? 'jobs.protect.kept' : 'transfer.kept', { count: job.kept }));
    return out;
  }
</script>

{#if open}
  <section
    class="jobs-popup"
    aria-label={t('jobs.title')}
    bind:clientHeight={jobs.popupHeight}
    transition:mSlide
  >
    <ul role="status" aria-live="polite">
      {#if orphans}
        <li class="notice orphans" transition:mRise>
          <div class="body">
            <button class="btn icon ghost close" type="button" aria-label={t('jobs.later')} title={t('jobs.later')} onclick={() => later(() => tags.postpone())}>
              <Icon name="close" size={14} />
            </button>
            <p class="title">
              {tags.pending.length === 1
                ? t('tags.orphan', { tag: tags.pending[0] })
                : t('tags.orphans', { count: tags.pending.length })}
            </p>
            <div class="answers">
              <button class="btn" type="button" onclick={() => tags.settle([...tags.pending], 'keep')}>
                {t(tags.pending.length === 1 ? 'tags.orphan.keep' : 'tags.orphans.keepAll')}
              </button>
              <button class="btn" type="button" onclick={() => tags.settle([...tags.pending], 'delete')}>
                {t(tags.pending.length === 1 ? 'tags.orphan.delete' : 'tags.orphans.deleteAll')}
              </button>
              {#if tags.pending.length > 1}
                <button class="btn ghost" type="button" aria-expanded={review} onclick={() => (review = !review)}>
                  {t('tags.orphans.review')}
                </button>
              {/if}
            </div>
            {#if review}
              <ul class="review">
                {#each tags.pending as name (name)}
                  <li transition:mRise>
                    <span class="name">{name}</span>
                    <button class="btn icon ghost" type="button" aria-label={t('tags.orphans.keepOne', { tag: name })} title={t('tags.orphans.keepOne', { tag: name })} onclick={() => tags.settle([name], 'keep')}>
                      <Icon name="check" size={14} />
                    </button>
                    <button class="btn icon ghost" type="button" aria-label={t('tags.orphans.deleteOne', { tag: name })} title={t('tags.orphans.deleteOne', { tag: name })} onclick={() => tags.settle([name], 'delete')}>
                      <Icon name="trash" size={14} />
                    </button>
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
        </li>
      {/if}
      {#each waiting as notice (notice.id)}
        <li class="notice" transition:mRise>
          <div class="body">
            <button class="btn icon ghost close" type="button" aria-label={t('jobs.later')} title={t('jobs.later')} onclick={() => later(() => notices.postpone(notice.id))}>
              <Icon name="close" size={14} />
            </button>
            <p class="title">{notice.text}</p>
            <div class="answers">
              {#each notice.actions as action (action.label)}
                <button class="btn" type="button" onclick={() => action.run()}>{action.label}</button>
              {/each}
            </div>
          </div>
        </li>
      {/each}
      {#each jobs.visible as job (job.id)}
        <li class={{ finished: job.finished, stopped: job.problem !== null && job.problem !== 'cancelled', paused: job.paused, cancelled: job.problem === 'cancelled' }} transition:mRise>
          <span class="icon" aria-hidden="true">
            <Icon name={job.problem ? 'close' : job.finished ? 'check' : job.paused ? 'pause' : ICONS[job.kind]} size={16} />
          </span>
          <div class="body">
            <p class="title">{title(job)}</p>
            {#each notes(job) as note (note)}
              <p class="note">{note}</p>
            {/each}
            {#if !job.finished}
              <div
                class="bar"
                role="progressbar"
                aria-valuemin="0"
                aria-valuemax={job.total}
                aria-valuenow={processed(job)}
              >
                <span style:width="{share(job) * 100}%"></span>
              </div>
            {/if}
          </div>
          {#if job.stoppable && !job.cancelling && !job.finished}
            <div class="orders">
              <button class="btn icon ghost close" type="button" aria-label={t(job.paused ? 'jobs.resume' : 'jobs.pause')} title={t(job.paused ? 'jobs.resume' : 'jobs.pause')} onclick={() => jobs.order(job.id, job.paused ? 'resume' : 'pause')}>
                <Icon name={job.paused ? 'play' : 'pause'} size={14} />
              </button>
              <button class="btn icon ghost close" type="button" aria-label={t('jobs.cancel')} title={t('jobs.cancel')} onclick={() => jobs.order(job.id, 'cancel')}>
                <Icon name="close" size={14} />
              </button>
            </div>
          {/if}
          {#if job.finished}
            <button
              class="btn icon ghost close"
              type="button"
              aria-label={t('jobs.dismiss')}
              onclick={() => jobs.dismiss(job.id)}
            >
              <Icon name="close" size={14} />
            </button>
          {/if}
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  .notice .body {
    position: relative;
  }
  .notice .close {
    position: absolute;
    top: -4px;
    right: -6px;
  }
  .notice .title {
    padding-right: 26px;
    white-space: normal;
    overflow-wrap: anywhere;
  }
  .review {
    max-height: 180px;
    margin-top: 8px;
    overflow-y: auto;
  }
  .review li {
    align-items: center;
    padding: 2px 4px;
  }
  .review .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .answers {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 8px;
  }
  .jobs-popup {
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: 49;
    width: min(340px, calc(100vw - 32px));
    padding: 6px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.35);
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 10px;
    border-radius: var(--radius-m);
  }
  li > .icon {
    display: grid;
    place-items: center;
    flex: none;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, transparent);
    transition:
      color var(--m-micro) ease-out,
      background var(--m-micro) ease-out;
  }
  .finished > .icon {
    color: var(--success);
    background: color-mix(in srgb, var(--success) 14%, transparent);
  }
  .stopped > .icon {
    color: var(--danger);
    background: color-mix(in srgb, var(--danger) 14%, transparent);
  }
  .paused > .icon,
  .cancelled > .icon {
    color: var(--text-2);
    background: var(--surface-3);
  }
  .paused .bar span {
    background: var(--text-2);
  }
  .orders {
    display: flex;
    flex: none;
  }
  .body {
    flex: 1;
    min-width: 0;
  }
  .title {
    margin: 4px 0 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .note {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--text-2);
  }
  .bar {
    height: 4px;
    margin-top: 8px;
    overflow: hidden;
    border-radius: 2px;
    background: var(--surface-3);
  }
  .bar span {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--accent);
    transition: width var(--m-view) ease-out;
  }
  .close {
    flex: none;
    width: 28px;
    height: 28px;
  }
</style>
