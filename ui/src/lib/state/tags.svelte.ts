/**
 * Tags the user manages (docs/tags.md): the list the editor and manager read, and
 * what happens after a change: the library refreshes, and a tag left without
 * files is kept, deleted or asked about, as the settings say.
 */
import { api } from '../api';
import type { TagInfo, ZoneKind } from '../api/types';
import { t } from '../i18n/index.svelte';
import { library } from './library.svelte';
import { notices } from './notices.svelte';
import { settings } from './settings.svelte';

class Tags {
  /** Every tag this session can read, most used first. */
  all = $state<TagInfo[]>([]);
  /** Tags left without files that wait for an answer: one card, however many there are. */
  pending = $state<string[]>([]);
  /** The pending card is in the popup; after a while it only waits in the tasks list. */
  pendingPopup = $state(false);
  private pendingTimer: ReturnType<typeof setTimeout> | undefined;
  /** The tag manager dialog is open. */
  managerOpen = $state(false);
  /** The files whose tags are being edited together, while that panel is open. */
  editing = $state.raw<string[] | null>(null);

  /** The zones a tag can be sent to: Public and each protected zone, locked or not. */
  zoneStates = $derived(
    library.tree.filter((n) => n.zoneRoot).map((n): { zone: ZoneKind; locked: boolean } => ({ zone: n.zone, locked: n.locked })),
  );

  /** The colour of a tag, if it has one. */
  colorOf(name: string): string | null {
    const wanted = name.toLowerCase();
    return this.all.find((x) => x.name.toLowerCase() === wanted)?.color ?? null;
  }

  async refresh(): Promise<void> {
    try {
      this.all = await api.listAllTags();
    } catch {
      this.all = [];
    }
  }

  /** Gives tags to items, making the ones that are new. */
  async assign(ids: string[], names: string[]): Promise<void> {
    await api.tagItems(ids, names);
    // A tag that has files again is not an orphan any more, whatever was asked before.
    const used = names.map((n) => n.trim().toLowerCase().replace(/\s+/g, '_'));
    this.pending = this.pending.filter((p) => !used.includes(p.toLowerCase()));
    await this.changed();
  }

  /** Takes a tag off items and deals with it if that was its last file. */
  async remove(ids: string[], tag: string): Promise<void> {
    const orphans = await api.untagItems(ids, tag);
    await this.changed();
    await this.orphaned(orphans);
  }

  async rename(from: string, to: string): Promise<void> {
    await api.renameTag(from, to);
    await this.changed();
  }

  async delete(name: string): Promise<void> {
    await api.deleteTag(name);
    await this.changed();
  }

  /** Orphans found after a change: the settings decide, or the user is asked in the widget. */
  async orphaned(names: string[]): Promise<void> {
    for (const name of names) {
      if (settings.orphanPolicy === 'keep') await api.keepTag(name);
      else if (settings.orphanPolicy === 'delete') await this.delete(name);
      else if (!this.pending.includes(name)) this.pending = [...this.pending, name];
    }
    if (this.pending.length > 0) {
      this.pendingPopup = true;
      clearTimeout(this.pendingTimer);
      this.pendingTimer = setTimeout(() => (this.pendingPopup = false), 12000);
    }
  }

  /** Takes the question out of the popup. Nothing is decided: the tags wait, kept, in the tasks list. */
  postpone(): void {
    clearTimeout(this.pendingTimer);
    this.pendingPopup = false;
  }

  /** Answers for some of the pending tags. Only the ones that still have no files are touched. */
  async settle(names: string[], action: 'keep' | 'delete'): Promise<void> {
    this.pending = this.pending.filter((p) => !names.includes(p));
    const still = new Set((await api.listOrphanTags()).map((n) => n.toLowerCase()));
    for (const name of names.filter((n) => still.has(n.toLowerCase()))) {
      if (action === 'keep') await api.keepTag(name);
      else await api.deleteTag(name);
    }
    await this.changed();
  }

  /** Existing tags that look like a mistyped `name`; none when suggestions are off. */
  async similar(name: string): Promise<string[]> {
    if (!settings.suggestTagTypos || name.trim() === '') return [];
    try {
      return await api.similarTags(name);
    } catch {
      return [];
    }
  }

  private async changed(): Promise<void> {
    await this.refresh();
    await library.refresh();
  }
}

export const tags = new Tags();
