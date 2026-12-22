/** Navigation and lock state for this session (one browser tab = one session). */
import { SvelteSet } from 'svelte/reactivity';
import { api } from '../api';
import type { FolderNode, TagFilter, ZoneKind } from '../api/types';
import { jobs } from './jobs.svelte';
import { selection } from './selection.svelte';
import { settings } from './settings.svelte';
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
  const hidden: FolderNode = { id: 'zone-hidden', name: '', zone: 'hidden', zoneRoot: true, locked: true, children: [] };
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
  hasMaster = $state(false);

  /** Ancestors of the current folder, current folder last. Empty at root. */
  path = $derived(findPath(this.tree, this.currentId) ?? []);
  current = $derived<FolderNode | null>(this.path.at(-1) ?? null);
  filtering = $derived(this.text.trim() !== '' || this.tags.length > 0);

  async refresh(): Promise<void> {
    this.tree = withHiddenPlaceholder(await api.getTree());
    this.hasMaster = await api.hasMaster();
    if (this.currentId !== ROOT_ID && !findPath(this.tree, this.currentId)) {
      this.currentId = ROOT_ID;
    }
    this.version++;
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

  navigate(id: string): void {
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

  async unlockPrivate(password: string): Promise<boolean> {
    const ok = await api.unlockZone('private', password);
    if (ok) {
      await this.refresh();
      this.expanded.add('zone-private');
    }
    return ok;
  }

  async unlockFolder(id: string, password: string): Promise<boolean> {
    const ok = await api.unlockFolder(id, password);
    if (ok) await this.refresh();
    return ok;
  }

  async revealHidden(password: string): Promise<boolean> {
    const ok = await api.revealHidden(password);
    if (ok) {
      await this.refresh();
      this.navigate('zone-hidden');
      this.expanded.add('zone-hidden');
    }
    return ok;
  }

  async unlockWithMaster(password: string): Promise<boolean> {
    const ok = await api.unlockWithMaster(password);
    if (ok) {
      await this.refresh();
      this.expanded.add('zone-private');
      this.expanded.add('zone-hidden');
    }
    return ok;
  }

  async setMaster(password: string): Promise<'ok' | 'zones_locked'> {
    const result = await api.setMaster(password);
    this.hasMaster = await api.hasMaster();
    return result;
  }

  async removeMaster(password: string): Promise<boolean> {
    const ok = await api.removeMaster(password);
    this.hasMaster = await api.hasMaster();
    return ok;
  }

  /** True when every protected zone is open, which setting a master requires. */
  get allZonesOpen(): boolean {
    return this.tree.filter((z) => z.zone !== 'public').every((z) => !z.locked) &&
      this.tree.some((z) => z.zone === 'hidden');
  }

  /** Drops what is on screen at once, before the tree is read again. */
  private forgetListed(zone?: ZoneKind): void {
    jobs.forgetZone(zone);
    viewer.index = null;
    // Nothing of a locked zone stays selected, open in the viewer or listed.
    selection.clear();
    this.version++;
  }

  async lockZone(zone: ZoneKind): Promise<void> {
    await api.lockZone(zone);
    this.forgetListed(zone);
    await this.refresh();
  }

  async lockAll(): Promise<void> {
    await api.lockAll();
    this.forgetListed();
    this.text = '';
    this.tags = [];
    await this.refresh();
  }
}

export const library = new Library();
