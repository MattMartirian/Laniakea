import { api } from '../api';
import type { PendingTagRename, TagSyncMode } from '../api/types';

/**
 * Tags renamed in another zone while a zone was locked. In the default mode the service makes the zone follow
 * by itself when it opens; in "ask" mode the renames it has not followed wait here for the user's answer.
 */
class TagSync {
  mode = $state<TagSyncMode>('auto');
  pending = $state<PendingTagRename[]>([]);

  async load(): Promise<void> {
    this.mode = await api.tagSync();
  }

  async setMode(mode: TagSyncMode): Promise<void> {
    this.mode = mode;
    try {
      await api.setTagSync(mode);
    } finally {
      await this.load();
    }
  }

  /** What is waiting for an answer (always nothing in the automatic mode). */
  async refreshPending(): Promise<void> {
    this.pending = this.mode === 'ask' ? await api.pendingTagRenames() : [];
  }

  async resolve(item: PendingTagRename, join: boolean): Promise<void> {
    await api.resolveTagRename(item.zone, item.id, join);
    this.pending = this.pending.filter((p) => !(p.id === item.id && p.zone === item.zone));
  }
}

export const tagSync = new TagSync();
