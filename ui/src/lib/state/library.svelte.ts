/** Navigation and lock state for this session (one browser tab = one session). */
import { SvelteSet } from 'svelte/reactivity';
import { api } from '../api';
import type { FolderNode, TagFilter, ZoneKind } from '../api/types';
import { recentThumbs } from '../thumb-cache';
import { tellCutTransfers } from './cut-transfers';
import { dialogs } from './dialogs.svelte';
import { jobs } from './jobs.svelte';
import { notices } from './notices.svelte';
import { selection } from './selection.svelte';
import { settings } from './settings.svelte';
import { toasts } from './toasts.svelte';
import { viewer } from './viewer.svelte';

export const ROOT_ID = 'root';

function findPath(nodes: FolderNode[], id: string, trail: FolderNode[] = []): FolderNode[] | null {
  for (const node of nodes) {
    const next = [...trail, node];
    if (node.id === id) return next;
    const found = findPath(node.children, id, next);
    if (found) return found;
  }
  return null;
}

/**
 * The service lists Hidden only once it is open (INV-S6). With the setting on,
 * the UI lists it locked anyway, so it can be opened from the tree.
 */
function withHiddenPlaceholder(tree: FolderNode[]): FolderNode[] {
  if (!settings.showHiddenZone || tree.some((z) => z.zone === 'hidden')) return tree;
  const hidden: FolderNode = { id: 'zone-hidden', name: '', zone: 'hidden', zoneRoot: true, sealed: true, vault: false, nameHidden: false, locked: true, children: [] };
  return [...tree, hidden];
}

class Library {
  tree = $state<FolderNode[]>([]);
  currentId = $state(ROOT_ID);
  /** The welcome screen is up (layouts that have one); opening a folder leaves it. */
  home = $state(true);
  expanded = new SvelteSet<string>(['zone-public']);
  text = $state('');
  tags = $state<TagFilter[]>([]);
  /** Bumped on every lock change so views reload their data. */
  version = $state(0);

  /** Ancestors of the current folder, current folder last. Empty at root. */
  path = $derived(findPath(this.tree, this.currentId) ?? []);
  current = $derived<FolderNode | null>(this.path.at(-1) ?? null);
  filtering = $derived(this.text.trim() !== '' || this.tags.length > 0);

  /** A folder got or lost a password of its own, which gives it another id: whoever is in it stays in it. */
  replaced(from: string, to: string): void {
    if (this.path.some((folder) => folder.id === from)) this.currentId = to;
    this.history = this.history.map((id) => (id === from ? to : id));
    if (this.expanded.delete(from)) this.expanded.add(to);
  }

  /** Whatever lists the library reads it again. A file may be in a more protected zone now, so no picture seen before is kept. */
  private changed(): void {
    recentThumbs.clear();
    this.version++;
  }

  async refresh(): Promise<void> {
    this.tree = withHiddenPlaceholder(await api.getTree());
    if (this.currentId !== ROOT_ID && !findPath(this.tree, this.currentId)) {
      this.currentId = ROOT_ID;
    }
    this.changed();
  }

  /** The folders from a zone root down to `id`, or null when it is not in the tree. */
  pathTo(id: string): FolderNode[] | null {
    return findPath(this.tree, id);
  }

  find(id: string): FolderNode | null {
    return findPath(this.tree, id)?.at(-1) ?? null;
  }

  goHome(): void {
    this.navigate(ROOT_ID);
    this.home = true;
  }

  /** Folders left behind, the latest last. Going back pops it; nothing reached by going back is added. */
  history = $state<string[]>([]);

  /** Whether there is somewhere to go back to: an earlier folder, or a parent. */
  canGoBack = $derived(this.history.length > 0 || this.path.length > 0);
  canGoUp = $derived(this.path.length > 0);

  /** A place the user can still be taken to: the root, or a folder that is in the tree and not locked. */
  private reachable(id: string): boolean {
    return id === ROOT_ID || (this.find(id) !== null && this.find(id)?.locked !== true);
  }

  /** To the folder above this one; false when already at the root. */
  goUp(record = true): boolean {
    if (this.path.length === 0) return false;
    this.go(this.path.at(-2)?.id ?? ROOT_ID, record);
    return true;
  }

  /** To the folder visited before this one, or when there is none, the one above. Neither is added to the history. */
  goBack(): boolean {
    while (this.history.length > 0) {
      const id = this.history.pop() as string;
      if (id !== this.currentId && this.reachable(id)) {
        this.go(id, false);
        return true;
      }
    }
    return this.goUp(false);
  }

  navigate(id: string): void {
    this.go(id, true);
  }

  private go(id: string, record: boolean): void {
    if (record && id !== this.currentId && !this.home) {
      this.history.push(this.currentId);
      if (this.history.length > 100) this.history.shift();
    }
    this.home = false;
    this.currentId = id;
    this.text = '';
    this.tags = [];
    for (const node of findPath(this.tree, id) ?? []) {
      if (node.id !== id) this.expanded.add(node.id);
    }
  }

  toggleExpanded(id: string, open = !this.expanded.has(id)): void {
    if (open) this.expanded.add(id);
    else this.expanded.delete(id);
  }

  addTag(tag: string, exclude = false): void {
    if (!this.tags.some((f) => f.tag === tag)) this.tags = [...this.tags, { tag, exclude }];
  }

  removeTag(tag: string): void {
    this.tags = this.tags.filter((f) => f.tag !== tag);
  }

  /** Left click: the positive list, include then "any of" then off. An excluded tag starts it again. */
  includeTag(tag: string): void {
    const current = this.tags.find((f) => f.tag === tag);
    if (!current || current.exclude) this.setTag(tag, { tag, exclude: false });
    else if (!current.any) this.setTag(tag, { tag, exclude: false, any: true });
    else this.removeTag(tag);
  }

  /** Right click: the negative list, exclude then off. */
  excludeTag(tag: string): void {
    const current = this.tags.find((f) => f.tag === tag);
    if (current?.exclude) this.removeTag(tag);
    else this.setTag(tag, { tag, exclude: true });
  }

  private setTag(tag: string, filter: TagFilter): void {
    this.tags = this.tags.some((f) => f.tag === tag) ? this.tags.map((f) => (f.tag === tag ? filter : f)) : [...this.tags, filter];
  }

  /** The tag filters as the service wants them: all of, none of, and at least one of. */
  queryTags(): { tags: TagFilter[]; anyTags: string[] } {
    return {
      tags: this.tags.filter((f) => !f.any).map((f) => ({ tag: f.tag, exclude: f.exclude })),
      anyTags: this.tags.filter((f) => f.any).map((f) => f.tag),
    };
  }

  /**
   * `settled` runs once the service has said yes and before the view changes, so an animation can play without
   * the answer waiting for it: a wrong password gets its answer at the same time as before.
   */
  async unlockPrivate(password: string, settled?: () => Promise<void>): Promise<boolean> {
    const ok = await api.unlockZone('private', password);
    if (ok) {
      await settled?.();
      await this.opened();
      this.expanded.add('zone-private');
    }
    return ok;
  }

  async unlockVault(id: string, password: string, settled?: () => Promise<void>): Promise<boolean> {
    const ok = await api.unlockVault(id, password);
    if (ok) {
      await settled?.();
      await this.opened();
    }
    return ok;
  }

  async revealHidden(password: string, settled?: () => Promise<void>): Promise<boolean> {
    const ok = await api.revealHidden(password);
    if (ok) {
      await settled?.();
      await this.opened();
      this.navigate('zone-hidden');
      this.expanded.add('zone-hidden');
    }
    return ok;
  }

  async unlockWithMaster(password: string): Promise<boolean> {
    const ok = await api.unlockWithMaster(password);
    if (ok) {
      await this.opened();
      this.expanded.add('zone-private');
      this.expanded.add('zone-hidden');
    }
    return ok;
  }

  /** A zone has opened: shows it, and tells how a transfer to it that was cut ended. */
  private async opened(): Promise<void> {
    await this.refresh();
    void tellCutTransfers();
  }

  /** Drops what is on screen at once, before the tree is read again. */
  private forgetListed(zone?: ZoneKind): void {
    jobs.forgetZone(zone);
    notices.forgetZone(zone);
    viewer.index = null;
    // Nothing of a locked zone stays selected, open in the viewer or listed.
    selection.clear();
    // A message may name a file of the zone, or offer to undo a move out of it.
    toasts.clear();
    dialogs.draggingOut = null;
    dialogs.vault = null;
    this.changed();
  }

  /** Another library is open now, with every zone locked: nothing of the last one stays on screen or can be undone. */
  async switched(): Promise<void> {
    this.forgetListed();
    this.navigate(ROOT_ID);
    this.history = [];
    this.expanded.clear();
    this.expanded.add('zone-public');
    await this.refresh();
  }

  async lockZone(zone: ZoneKind): Promise<void> {
    recentThumbs.clear();
    await api.lockZone(zone);
    this.forgetListed(zone);
    await this.refresh();
  }

  async lockVault(id: string): Promise<void> {
    recentThumbs.clear();
    await api.lockVault(id);
    // Whatever was protected goes from the screen: some of it may be from this folder.
    this.forgetListed();
    await this.refresh();
  }

  async lockAll(): Promise<void> {
    recentThumbs.clear();
    await api.lockAll();
    this.forgetListed();
    this.text = '';
    this.tags = [];
    await this.refresh();
  }
}

export const library = new Library();
