/**
 * Background jobs the user started (import, delete, export, move between zones, protect a folder): what the header icon
 * and the jobs pop-up show. Polls the service only while a job runs, and
 * refreshes the library as their results land.
 */
import { api } from '../api';
import type { Job, JobKind, JobOrder, ZoneKind } from '../api/types';
import { t } from '../i18n/index.svelte';
import { library } from './library.svelte';
import { notices, type NoticeAction } from './notices.svelte';

const POLL_MS = 250;
/** A finished job stays in the pop-up this long. */
const LINGER_MS = 4500;
/** The header icon shows its green check this long after the last job ends. */
const DONE_MS = 2500;
/** Refresh the open folder at most this often while files keep arriving. */
const REFRESH_MS = 1500;
/** The speed of a job is that of about this long, so it neither jumps nor lags behind. */
const RATE_MS = 3000;

export interface TrackedJob extends Job {
  /** What the job is about: a file or folder name, or a count. Never sent anywhere. */
  subject: string;
  /** Destination folder name of an import or an export. */
  folderLabel: string;
  /** The zone the job writes to, or reads from when it exports: its names go when that zone locks. */
  zone: ZoneKind;
  /** Asks for it again without the files that cannot come, when one of them made it be called off. */
  retry?: () => void;
  /** Called when it ends, unless it was called off. */
  onDone?: (job: Job) => void;
  /** The user cancelled it, and what it was doing is being taken back. */
  cancelling: boolean;
  /** Hidden from the pop-up (lingered long enough, or closed). */
  dismissed: boolean;
  /** Bytes per second lately; 0 while it is not known, and while it is paused. */
  rate: number;
  /** Counts toward the header icon's ring (the current batch). */
  inBatch: boolean;
}

/** What the UI knows about a job and the service does not say. */
type Details = Partial<Pick<TrackedJob, 'folderLabel' | 'zone' | 'retry' | 'onDone'>>;

class Jobs {
  list = $state<TrackedJob[]>([]);
  /** Briefly true when the last running job ends: the icon turns green. */
  justFinished = $state(false);
  /** Shows the pop-up once even when it is turned off (the header icon was clicked). */
  peek = $state(false);
  /** Height of the pop-up on screen, so toasts can sit above it. */
  popupHeight = $state(0);

  running = $derived(this.list.filter((j) => !j.finished));
  /** Jobs the pop-up shows. */
  visible = $derived(this.list.filter((j) => !j.dismissed));
  /** Share of the current batch that is done, 0 to 1. */
  progress = $derived.by(() => {
    const batch = this.list.filter((j) => j.inBatch);
    return batch.length === 0 ? 1 : batch.reduce((sum, j) => sum + share(j), 0) / batch.length;
  });

  private timer: ReturnType<typeof setTimeout> | null = null;
  private doneTimer: ReturnType<typeof setTimeout> | null = null;
  private lastRefresh = 0;
  /** Where each running job was at each of the last polls. */
  private samples = new Map<string, { at: number; bytes: number }[]>();

  /** Follows a job the service just started. */
  track(id: string, kind: JobKind, subject: string, details: Details = {}): void {
    const job: TrackedJob = {
      id,
      kind,
      folderId: null,
      total: 1,
      done: 0,
      totalBytes: 0,
      doneBytes: 0,
      skipped: 0,
      failed: 0,
      kept: 0,
      problem: null,
      blocked: null,
      finished: false,
      paused: false,
      stoppable: false,
      cancelling: false,
      subject,
      folderLabel: '',
      zone: 'public',
      ...details,
      dismissed: false,
      rate: 0,
      inBatch: true,
    };
    // Once the icon is back at rest, a new job starts a new batch.
    if (this.running.length === 0 && !this.justFinished) {
      for (const old of this.list) old.inBatch = false;
    }
    this.justFinished = false;
    if (this.doneTimer) clearTimeout(this.doneTimer);
    this.list = [...this.list, job];
    this.schedule(0);
  }

  /** Drops every job of a zone that locked (all protected zones when `zone` is omitted), names included. */
  forgetZone(zone?: ZoneKind): void {
    this.list = this.list.filter((j) => j.zone === 'public' || (zone !== undefined && j.zone !== zone));
  }

  /** Pauses, resumes or cancels a job. One that is ending goes on, and the next poll shows how it ended. */
  async order(id: string, order: JobOrder): Promise<void> {
    const taken = await api.orderJob(id, order).catch(() => false);
    const job = this.list.find((j) => j.id === id);
    if (!job || !taken || job.finished) return;
    job.paused = order === 'pause';
    if (order === 'cancel') job.cancelling = true;
  }

  /** Hides a finished job from the pop-up. */
  dismiss(id: string): void {
    const job = this.list.find((j) => j.id === id);
    if (job && job.finished) job.dismissed = true;
    this.prune();
  }

  /** Forgets jobs that neither the pop-up nor the icon shows any more. */
  private prune(): void {
    this.list = this.list.filter((j) => !j.finished || !j.dismissed || (j.inBatch && !this.atRest));
  }

  private get atRest(): boolean {
    return this.running.length === 0 && !this.justFinished;
  }

  private ended(job: TrackedJob): void {
    this.samples.delete(job.id);
    job.finished = true;
    // Whoever cancelled it knows why, and the pop-up says what stayed done.
    if (job.problem === 'cancelled') {
      if (job.done > 0) job.onDone?.(job);
    } else if (job.problem) this.explain(job);
    else job.onDone?.(job);
    setTimeout(() => this.dismiss(job.id), LINGER_MS);
  }

  /** Says why a job was called off. It waits for an answer, because the job itself leaves the pop-up on its own. */
  private explain(job: TrackedJob): void {
    const vars = { name: job.subject, folder: job.folderLabel, file: job.blocked ?? '' };
    const actions: NoticeAction[] = [{ label: t('common.ok'), run: () => {} }];
    const what = job.kind === 'move' || job.kind === 'protect' || job.kind === 'unprotect' ? job.kind : 'transfer';
    let text = t(job.problem === 'no_space' ? 'transfer.noSpace' : `${what}.failed`, vars);
    if (job.blocked) {
      text = t(`${what}.blocked`, vars);
      if (job.retry) actions.unshift({ label: t('transfer.leaveOut'), run: job.retry });
    }
    notices.ask(text, actions, job.zone);
  }

  private schedule(delay: number): void {
    if (this.timer === null) this.timer = setTimeout(() => void this.poll(), delay);
  }

  private rateOf(job: Job): number {
    const now = Date.now();
    // What it did before a pause says nothing of how it goes after.
    const before = job.paused ? [] : (this.samples.get(job.id) ?? []).filter((s) => now - s.at <= RATE_MS);
    this.samples.set(job.id, [...before, { at: now, bytes: job.doneBytes }]);
    const first = before[0];
    // Too soon to tell.
    if (!first || now - first.at < POLL_MS * 3) return 0;
    return Math.max(0, ((job.doneBytes - first.bytes) * 1000) / (now - first.at));
  }

  private async poll(): Promise<void> {
    this.timer = null;
    let fresh: Job[];
    try {
      fresh = await api.listJobs();
    } catch {
      this.schedule(POLL_MS * 4);
      return;
    }
    let ended = false;
    let progressed = false;
    for (const job of this.list) {
      const update = fresh.find((f) => f.id === job.id);
      // Gone from the service (restarted, or pruned): treat it as over.
      if (job.finished) continue;
      if (!update) {
        ended = true;
        this.ended(job);
        continue;
      }
      if (processed(update) !== processed(job)) progressed = true;
      Object.assign(job, { total: update.total, done: update.done, skipped: update.skipped, failed: update.failed });
      Object.assign(job, { totalBytes: update.totalBytes, doneBytes: update.doneBytes });
      Object.assign(job, { kept: update.kept, problem: update.problem, blocked: update.blocked });
      Object.assign(job, { paused: update.paused, stoppable: update.stoppable });
      job.folderId = update.folderId;
      job.rate = update.finished ? 0 : this.rateOf(update);
      if (update.finished) {
        ended = true;
        this.ended(job);
      }
    }
    const now = Date.now();
    if (ended || (progressed && now - this.lastRefresh > REFRESH_MS)) {
      this.lastRefresh = now;
      void library.refresh();
    }
    if (this.running.length > 0) {
      this.schedule(POLL_MS);
    } else if (ended) {
      this.justFinished = true;
      this.doneTimer = setTimeout(() => {
        this.justFinished = false;
        this.prune();
      }, DONE_MS);
    }
  }
}

/** Files or entries the job has gone through, whatever the outcome. */
export function processed(job: Job): number {
  return job.done + job.skipped + job.failed;
}

/** How much of a job is done, 0 to 1: by bytes when they are known, so one big file moves the bar as many small ones do. */
export function share(job: Job): number {
  if (job.finished) return 1;
  if (job.totalBytes > 0) return Math.min(1, job.doneBytes / job.totalBytes);
  return job.total === 0 ? 1 : processed(job) / job.total;
}

export const jobs = new Jobs();
