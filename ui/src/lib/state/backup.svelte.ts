/**
 * The backup or restore under way. The service does the work; this follows it, whatever screen is open, and says how
 * it ended.
 */
import { api } from '../api';
import type { BackupMerged, BackupParts, BackupProgress, RestoreTarget } from '../api/types';
import { formatCount } from '../format';
import { t } from '../i18n/index.svelte';
import { errorText } from '../library-actions';
import { restoreWindowSettings, saveWindowSettings } from '../window-settings';
import { ApiError } from '../api/types';
import { library } from './library.svelte';
import { toasts } from './toasts.svelte';

const POLL_MS = 400;
/** What to say after the page load that ends a restore. */
const RESTORED_KEY = 'restored';

function mergedText({ added, renamed, same, failed }: BackupMerged): string {
  const lines = [t('backup.merged', { added: formatCount(added), same: formatCount(same) })];
  if (renamed > 0) lines.push(t('backup.merged.renamed', { count: formatCount(renamed) }));
  if (failed > 0) lines.push(t('backup.merged.failed', { count: formatCount(failed) }));
  return lines.join(' ');
}

class Backup {
  progress = $state<BackupProgress | null>(null);
  /** Why the last one failed, until the next one starts. */
  failure = $state<{ restore: boolean; text: string; unread: string[] } | null>(null);
  private following = false;

  get running(): boolean {
    return this.progress !== null;
  }

  /** At start: picks up one that was already going. */
  async load(): Promise<void> {
    const said = sessionStorage.getItem(RESTORED_KEY);
    if (said) {
      sessionStorage.removeItem(RESTORED_KEY);
      toasts.show(said);
    }
    await this.follow();
  }

  /** Resolves to false when the password is wrong. */
  async create(path: string, password: string, parts: BackupParts): Promise<boolean> {
    this.failure = null;
    const ok = await api.createBackup(path, password, parts, saveWindowSettings());
    if (ok) void this.follow();
    return ok;
  }

  /** Resolves to false when the password is wrong. */
  async restore(path: string, password: string, target: RestoreTarget): Promise<boolean> {
    this.failure = null;
    const ok = await api.restoreBackup(path, password, target);
    if (ok) void this.follow();
    return ok;
  }

  async cancel(): Promise<void> {
    await api.cancelBackup();
  }

  private async follow(): Promise<void> {
    if (this.following) return;
    this.following = true;
    try {
      for (;;) {
        const now = await api.backupProgress();
        if (!now) break;
        if (now.finished) {
          await api.dismissBackup();
          this.ended(now);
          break;
        }
        this.progress = now;
        await new Promise((resolve) => setTimeout(resolve, POLL_MS));
      }
    } catch {
      // The service went away: there is nothing left to follow.
    } finally {
      this.progress = null;
      this.following = false;
    }
  }

  private ended(last: BackupProgress): void {
    if (last.error) {
      this.failure = { restore: last.restore, text: errorText(new ApiError(last.error)), unread: last.unread };
      toasts.show(this.failure.text);
      // It had closed the protected zones, and some files may have been added already.
      if (last.step === 'merging') void library.switched();
    } else if (last.restore) {
      // Another library, and maybe another theme and view: everything starts over.
      if (last.window) restoreWindowSettings(last.window);
      sessionStorage.setItem(RESTORED_KEY, last.merged ? mergedText(last.merged) : t('backup.restored'));
      location.reload();
    } else {
      toasts.show(t('backup.done'));
    }
  }
}

export const backup = new Backup();
