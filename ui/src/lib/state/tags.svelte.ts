/**
 * Tags the user manages (docs/tags.md): the list the editor and manager read, and
 * what happens after a change: the library refreshes, and a tag left without
 * files is kept, deleted or asked about, as the settings say.
 */
import { api } from '../api';
import type { TagInfo } from '../api/types';
import { t } from '../i18n/index.svelte';
import { library } from './library.svelte';
import { notices } from './notices.svelte';
import { settings } from './settings.svelte';

class Tags {
  /** Every tag this session can read, most used first. */
  all = $state<TagInfo[]>([]);
  /** The tag manager dialog is open. */
  managerOpen = $state(false);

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
      else {
        notices.ask(t('tags.orphan', { tag: name }), [
          { label: t('tags.orphan.keep'), run: () => api.keepTag(name) },
          { label: t('tags.orphan.delete'), run: () => this.delete(name) },
        ]);
      }
    }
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
