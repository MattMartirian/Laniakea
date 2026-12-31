/**
 * In-memory stand-in for the Laniakea service. It follows the same rules the
 * real service must follow, so the UI is built against them from day one:
 * - locked and non-existent folders fail the same way (INV-S6),
 * - unlocking always takes the same time, right or wrong (OD-16),
 * - locked zones never expose names or counts (INV-S7).
 */
import {
  ApiError,
  type FolderCheck,
  type FolderNode,
  type DeletePolicy,
  type FolderSlot,
  type FolderView,
  type Job,
  type JobOrder,
  type CutTransfer,
  type TransferCheck,
  type ImportMode,
  type ProtectedSettings,
  type Item,
  type ItemPage,
  type ItemQuery,
  type LibraryApi,
  type LibraryStatus,
  type MovedItem,
  type MoveResult,
  type MoveSource,
  type MoveStart,
  type PendingTagRename,
  type TagSyncMode,
  type SetupRequest,
  type SortKey,
  type TagCount,
  type TagCounts,
  type TagInfo,
  type TrashEntry,
  type ViewChange,
  type ProtectRequest,
  type ZoneKind,
  type ZoneRef,
  type ExifEntry,
  type AudioInfo,
  type VideoMark,
} from './types';
import { MOCK_PASSWORDS, ZONES, type FolderSpec } from '../mock/fixtures';
import { generateItems } from '../mock/items';
import { mockAudioInfo, mockTune } from '../mock/tune';
import { randomPastel } from '../color';
import { hashString } from '../mock/random';
import { similarTo } from '../mock/similar';

interface FolderRecord {
  id: string;
  name: string;
  zone: ZoneKind;
  zoneRoot: boolean;
  count: number;
  password?: string;
  nameHidden?: boolean;
  children: FolderRecord[];
}

/** What a file with a password of its own keeps to itself while it is locked. */
interface FileLock {
  password: string;
  nameHidden: boolean;
  tagsHidden: boolean;
}

const UNLOCK_DELAY_MS = 700;
/** Pretend work per file or folder, so job progress can be seen in dev. */
const JOB_STEP_MS = 350;
const KEEP_FINISHED_MS = 60_000;
const LIST_DELAY_MS = 40;

/** A stand-in for the service's shuffle: a mixed number from the id and the seed, the same for the same pair. */
function shuffleKey(id: string, seed: number): number {
  let h = (2166136261 ^ seed) >>> 0;
  for (let i = 0; i < id.length; i++) h = Math.imul(h ^ id.charCodeAt(i), 16777619) >>> 0;
  h = Math.imul(h ^ (h >>> 16), 2246822507) >>> 0;
  h = Math.imul(h ^ (h >>> 13), 3266489909) >>> 0;
  return (h ^ (h >>> 16)) >>> 0;
}

const COMPARE: Record<Exclude<SortKey, 'manual'>, (a: Item, b: Item) => number> = {
  newest: (a, b) => b.modified - a.modified,
  oldest: (a, b) => a.modified - b.modified,
  name: (a, b) => a.title.localeCompare(b.title),
  size: (a, b) => b.size - a.size,
};

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/** Pads an operation to a fixed duration so timing reveals nothing. */
async function constantTime<T>(work: () => T): Promise<T> {
  const started = performance.now();
  const result = work();
  await wait(Math.max(0, UNLOCK_DELAY_MS - (performance.now() - started)));
  return result;
}

function build(zone: ZoneKind, specs: FolderSpec[], path: string): FolderRecord[] {
  return specs.map((spec) => {
    const childPath = `${path}/${spec.name}`;
    return {
      id: `f${hashString(childPath).toString(36)}`,
      name: spec.name,
      zone,
      zoneRoot: false,
      count: spec.count,
      password: spec.password,
      children: build(zone, spec.children ?? [], childPath),
    };
  });
}

function zoneRecord(zone: ZoneKind): FolderRecord {
  return {
    id: `zone-${zone}`,
    name: zone,
    zone,
    zoneRoot: true,
    count: 0,
    children: build(zone, ZONES[zone], zone),
  };
}

export class MockApi implements LibraryApi {
  private zones = (['public', 'private', 'hidden'] as const).map(zoneRecord);
  private open = new Set<ZoneRef>(['public']);
  private openFolders = new Set<string>();
  /** Files with a password of their own, open while their id is in `openFolders`. */
  private fileLocks = new Map<string, FileLock>();
  private itemCache = new Map<string, Item[]>();
  /**
   * Mock only: kept in memory and lost on reload. The real service stores an
   * Argon2id keyslot that wraps the master key, never the password.
   */
  private masterPassword: string | null = 'master';
  /** The zones' own passwords; null means only the master opens that zone. */
  private zonePasswords: Record<'private' | 'hidden', string | null> = { ...MOCK_PASSWORDS };
  /** Last query result, so paging through 100k items does not re-sort each page. */
  private lastQuery: { key: string; items: Item[] } | null = null;
  private jobs: { job: Job; finishedAt: number }[] = [];
  private views = new Map<string, FolderView>();

  /** Runs `steps` one after another in the background, like the service. */
  private runJob(kind: Job['kind'], folderId: string | null, steps: (() => boolean)[]): string {
    const job: Job = {
      id: `j${Math.random().toString(36).slice(2)}`,
      kind,
      folderId,
      total: steps.length,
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
      stoppable: true,
    };
    const entry = { job, finishedAt: 0 };
    this.jobs.push(entry);
    void (async () => {
      for (const step of steps) {
        await wait(JOB_STEP_MS);
        while (job.paused) await wait(JOB_STEP_MS);
        if (job.problem) break;
        if (step()) job.done++;
        else job.failed++;
      }
      job.finished = true;
      job.stoppable = false;
      entry.finishedAt = Date.now();
    })();
    return job.id;
  }

  async status(): Promise<LibraryStatus> {
    return { library: 'mock', setUp: true, defaultLibrary: 'mock' };
  }

  async chooseLibrary(path: string): Promise<string> {
    return path;
  }

  async setupCheck(_path: string): Promise<FolderCheck> {
    return { empty: true, writable: true, enoughSpace: true, freeBytes: 50 * 2 ** 30 };
  }

  async setupLibrary(request: SetupRequest): Promise<string> {
    await new Promise((resolve) => setTimeout(resolve, 600));
    return request.path;
  }

  // There is no disk to copy here: Settings only offers backups when the real service is there.
  async createBackup(): Promise<boolean> {
    return false;
  }

  async inspectBackup(): Promise<null> {
    return null;
  }

  async restoreBackup(): Promise<boolean> {
    return false;
  }

  async backupProgress(): Promise<null> {
    return null;
  }

  async cancelBackup(): Promise<void> {}

  async dismissBackup(): Promise<void> {}

  async scan(): Promise<void> {}

  /** The mock has no files: cards keep their generated placeholders. */
  thumbUrl(_item: Item): string | null {
    return null;
  }

  /**
   * Only when a test hands it a file: `globalThis.__mockVideo` for videos, `__mockImages` (by id, else `*`) for
   * images. A song is a short tune made on the spot, so the player can be tried without any file.
   */
  fileUrl(item: Item): string | null {
    const hooks = globalThis as { __mockVideo?: string; __mockAudio?: string; __mockImages?: Record<string, string> };
    if (item.kind === 'video') return hooks.__mockVideo ?? null;
    if (item.kind === 'audio') return hooks.__mockAudio ?? (hooks.__mockAudio = mockTune());
    return item.kind === 'image' ? (hooks.__mockImages?.[item.id] ?? hooks.__mockImages?.['*'] ?? null) : null;
  }

  async setVideoMeta(id: string, meta: { width: number; height: number; duration: number }): Promise<void> {
    for (const items of this.itemCache.values()) {
      const item = items.find((i) => i.id === id);
      if (item) Object.assign(item, { width: meta.width, height: meta.height, duration: meta.duration });
    }
  }

  async setAudioMeta(id: string, durationMs: number): Promise<void> {
    for (const items of this.itemCache.values()) {
      const item = items.find((i) => i.id === id);
      if (item) item.duration = durationMs;
    }
  }

  async setThumbnail(): Promise<void> {}

  async restoreThumbnail(): Promise<void> {}

  /** A made-up song, so the player's views and the tags can be seen without a service. */
  async audioInfo(id: string): Promise<AudioInfo> {
    return mockAudioInfo(id);
  }

  /** A made-up camera, so the advanced panel can be seen without a service. */
  async itemExif(id: string): Promise<ExifEntry[]> {
    const item = [...this.itemCache.values()].flat().find((i) => i.id === id);
    if (item?.kind !== 'image') return [];
    return [
      { key: 'make', value: 'Acme' },
      { key: 'model', value: 'Cam 9' },
      { key: 'taken', value: '2026-08-14 17:32:05' },
      { key: 'exposure', value: '1/250 s' },
      { key: 'aperture', value: 'f/2.8' },
      { key: 'iso', value: '200' },
      { key: 'focal', value: '35 mm' },
      { key: 'gps', value: '-34.60370, -58.38160' },
    ];
  }

  private followed = new Map<string, number>();

  async resume(id: string): Promise<{ following: boolean; atMs: number }> {
    const at = this.followed.get(id);
    return { following: at !== undefined, atMs: at ?? 0 };
  }

  async setResume(id: string, following: boolean, atMs?: number): Promise<void> {
    if (!following) this.followed.delete(id);
    else this.followed.set(id, atMs === undefined ? (this.followed.get(id) ?? 0) : Math.round(atMs));
  }

  private eqs = new Map<string, unknown>();

  async eq(id: string): Promise<unknown | null> {
    return this.eqs.get(id) ?? null;
  }

  async setEq(id: string, settings: unknown | null): Promise<void> {
    if (settings === null) this.eqs.delete(id);
    else this.eqs.set(id, settings);
  }

  private marks = new Map<string, VideoMark[]>();
  private nextMark = 1;

  async listMarks(id: string): Promise<VideoMark[]> {
    return [...(this.marks.get(id) ?? [])].sort((a, b) => a.atMs - b.atMs || a.id - b.id);
  }

  async addMark(id: string, atMs: number, name: string): Promise<VideoMark> {
    const mark = { id: this.nextMark++, atMs: Math.round(atMs), name: name.trim() };
    this.marks.set(id, [...(this.marks.get(id) ?? []), mark]);
    return mark;
  }

  async renameMark(id: string, markId: number, name: string): Promise<void> {
    const mark = this.marks.get(id)?.find((m) => m.id === markId);
    if (!mark) throw new ApiError('not_found');
    mark.name = name.trim();
  }

  async deleteMark(id: string, markId: number): Promise<void> {
    const list = this.marks.get(id) ?? [];
    if (!list.some((m) => m.id === markId)) throw new ApiError('not_found');
    this.marks.set(id, list.filter((m) => m.id !== markId));
  }

  async createFolder(parentId: string, name: string): Promise<string> {
    const parent = this.find(parentId);
    const trimmed = name.trim();
    if (!parent) throw new ApiError('not_found');
    if (trimmed === '' || /[<>:"/\\|?*]/.test(trimmed)) throw new ApiError('invalid_name');
    if (parent.children.some((c) => c.name.toLowerCase() === trimmed.toLowerCase())) {
      throw new ApiError('name_taken');
    }
    const id = `f${hashString(`${parentId}/${trimmed}/${Date.now()}`).toString(36)}`;
    parent.children.push({ id, name: trimmed, zone: parent.zone, zoneRoot: false, count: 0, children: [] });
    return id;
  }

  async renameFolder(id: string, name: string): Promise<void> {
    const folder = this.find(id);
    if (!folder || folder.zoneRoot) throw new ApiError('not_found');
    if (name.trim() === '') throw new ApiError('invalid_name');
    folder.name = name.trim();
  }

  /** The mock has no files to copy: it only pretends, so progress shows. */
  async checkImport(): Promise<TransferCheck> {
    return { needed: 0, missing: 0, blockedCount: 0, blocked: [] };
  }

  async takeCutTransfers(): Promise<CutTransfer[]> {
    return [];
  }

  async startImport(folderId: string, paths: string[], _mode: ImportMode, _leaveOut: boolean): Promise<string> {
    if (!this.find(folderId)) throw new ApiError('not_found');
    return this.runJob('import', folderId, paths.map(() => () => true));
  }

  private trash: TrashEntry[] = [
    { id: 't1', kind: 'item', zone: 'public', vault: false, name: 'sunset-over-water.jpg', path: 'Inspiration/Travel', deleted: Date.now() - 2 * 86_400_000, size: 3_400_000, modified: Date.now() - 40 * 86_400_000, width: 4000, height: 2667, tags: ['sea', 'sunset'], items: 0 },
    { id: 't2', kind: 'item', zone: 'public', vault: false, name: 'logo-draft.png', path: 'Design', deleted: Date.now() - 9 * 86_400_000, size: 220_000, modified: Date.now() - 90 * 86_400_000, width: 1200, height: 1200, tags: [], items: 0 },
    { id: 't3', kind: 'folder', zone: 'public', vault: false, name: 'Old exports', path: 'Design/Old exports', deleted: Date.now() - 27 * 86_400_000, size: 0, modified: 0, width: 0, height: 0, tags: [], items: 48 },
    { id: 't4', kind: 'item', zone: 'private', vault: false, name: 'receipt.png', path: 'Papers', deleted: Date.now() - 4 * 86_400_000, size: 180_000, modified: Date.now() - 12 * 86_400_000, width: 900, height: 1300, tags: ['taxes'], items: 0 },
    { id: 't5', kind: 'item', zone: 'hidden', vault: false, name: 'note.png', path: '', deleted: Date.now() - 1 * 86_400_000, size: 90_000, modified: Date.now() - 3 * 86_400_000, width: 800, height: 600, tags: [], items: 0 },
  ];
  private policy: DeletePolicy = { public: false, private: false, hidden: false };

  async listTrash(zone: ZoneKind): Promise<TrashEntry[]> {
    await wait(LIST_DELAY_MS);
    return this.trash.filter((entry) => entry.zone === zone);
  }

  trashThumbUrl(_entry: TrashEntry): string | null {
    return null;
  }

  async restoreTrash(zone: ZoneKind, id: string): Promise<void> {
    await wait(LIST_DELAY_MS);
    if (!this.trash.some((entry) => entry.id === id && entry.zone === zone)) throw new ApiError('not_found');
    this.trash = this.trash.filter((entry) => entry.id !== id);
  }

  async purgeTrash(zone: ZoneKind, id: string): Promise<void> {
    await this.restoreTrash(zone, id);
  }

  async emptyTrash(zone: ZoneKind): Promise<number> {
    const gone = this.trash.filter((entry) => entry.zone === zone).length;
    this.trash = this.trash.filter((entry) => entry.zone !== zone);
    return gone;
  }

  private syncMode: TagSyncMode = 'auto';
  private pendingRenames: PendingTagRename[] = [{ id: 'r1', old: 'contracts', new: 'agreements', zone: 'private' }];

  async tagSync(): Promise<TagSyncMode> {
    return this.syncMode;
  }

  async setTagSync(mode: TagSyncMode): Promise<void> {
    this.syncMode = mode;
  }

  async pendingTagRenames(): Promise<PendingTagRename[]> {
    return this.pendingRenames.filter((p) => this.open.has(p.zone));
  }

  async resolveTagRename(_zone: ZoneRef, id: string, _join: boolean): Promise<void> {
    this.pendingRenames = this.pendingRenames.filter((p) => p.id !== id);
  }

  async deletePolicy(): Promise<DeletePolicy> {
    return { ...this.policy };
  }

  async setDeletePolicy(zone: ZoneKind, on: boolean): Promise<void> {
    this.policy = { ...this.policy, [zone]: on };
  }

  async startExport(itemIds: string[], _path: string): Promise<string> {
    return this.runJob('export', null, itemIds.map(() => () => true));
  }

  async startDelete(itemIds: string[], folderIds: string[]): Promise<string> {
    const dropItem = (id: string) => () => {
      for (const [folderId, items] of this.itemCache) {
        const at = items.findIndex((item) => item.id === id);
        if (at >= 0) {
          items.splice(at, 1);
          const folder = this.find(folderId);
          if (folder) folder.count--;
          this.lastQuery = null;
          return true;
        }
      }
      return false;
    };
    const dropFolder = (id: string) => () => {
      const remove = (list: FolderRecord[]): boolean => {
        const at = list.findIndex((f) => f.id === id && !f.zoneRoot);
        if (at >= 0) {
          list.splice(at, 1);
          return true;
        }
        return list.some((f) => remove(f.children));
      };
      this.lastQuery = null;
      return remove(this.zones);
    };
    return this.runJob('delete', null, [...itemIds.map(dropItem), ...folderIds.map(dropFolder)]);
  }

  async reveal(): Promise<void> {}

  async listJobs(): Promise<Job[]> {
    const now = Date.now();
    this.jobs = this.jobs.filter((e) => !e.job.finished || now - e.finishedAt < KEEP_FINISHED_MS);
    return this.jobs.map((e) => ({ ...e.job }));
  }

  async orderJob(id: string, order: JobOrder): Promise<boolean> {
    const job = this.jobs.find((e) => e.job.id === id)?.job;
    if (!job?.stoppable) return false;
    job.paused = order === 'pause';
    if (order === 'cancel') {
      job.stoppable = false;
      job.problem = 'cancelled';
    }
    return true;
  }

  async listViews(): Promise<FolderView[]> {
    return [...this.views.values()].map((v) => ({ ...v }));
  }

  async setViews(changes: ViewChange[]): Promise<void> {
    for (const { folderId, field, value, below } of changes) {
      const view = this.views.get(folderId) ?? { folderId };
      this.views.set(folderId, { ...view, [field]: value, [`${field}Below`]: below && value !== null });
    }
  }

  async checkMove(): Promise<TransferCheck> {
    return { needed: 0, missing: 0, blockedCount: 0, blocked: [] };
  }

  async moveResult(): Promise<MoveResult> {
    throw new ApiError('not_found');
  }

  async undoMove(done: MoveResult): Promise<string> {
    const back = (what: 'itemIds' | 'folderIds', moved: MovedItem) => () => {
      void this.startMove({ itemIds: [], folderIds: [], [what]: [moved.to] }, moved.fromFolder);
      return true;
    };
    return this.runJob('move', null, [...done.items.map((m) => back('itemIds', m)), ...done.folders.map((m) => back('folderIds', m))]);
  }

  async startMove(what: MoveSource, folderId: string): Promise<MoveStart> {
    const dest = this.find(folderId);
    if (!dest) throw new ApiError('not_found');
    const wanted = new Set(what.itemIds);
    const moved: MoveResult = { refused: 0, items: [], folders: [] };
    for (const [from, items] of this.itemCache) {
      if (from === folderId) continue;
      const taken = items.filter((i) => wanted.has(i.id));
      if (taken.length === 0) continue;
      this.itemCache.set(from, items.filter((i) => !wanted.has(i.id)));
      const source = this.find(from);
      if (source) source.count -= taken.length;
      for (const item of taken) {
        moved.items.push({ from: item.id, to: item.id, fromZone: item.zone, toZone: dest.zone, fromFolder: from, tags: [...item.tags], newTags: item.zone === dest.zone ? [] : [...item.tags] });
        item.zone = dest.zone;
        this.forget(item.id);
      }
      this.items(dest).push(...taken);
      dest.count += taken.length;
    }
    for (const id of what.folderIds) {
      const folder = this.find(id);
      if (!folder || folder.zoneRoot) continue;
      if (this.subtree(folder).includes(dest)) throw new ApiError('invalid_request');
      const parent = this.subtree('root').find((f) => f.children.includes(folder));
      if (!parent || parent === dest) continue;
      moved.folders.push({ from: id, to: id, fromZone: folder.zone, toZone: dest.zone, fromFolder: parent.id, tags: [], newTags: [] });
      parent.children.splice(parent.children.indexOf(folder), 1);
      dest.children.push(folder);
      for (const inside of this.subtree(folder)) {
        inside.zone = dest.zone;
        for (const item of this.items(inside)) item.zone = dest.zone;
      }
    }
    this.lastQuery = null;
    return { id: null, result: moved };
  }

  /** Manual order: position of each placed item in its folder. */
  private positions = new Map<string, number>();
  private placeKey = (view: string, id: string) => `${view}\u0000${id}`;
  /** A moved item starts over in every view that placed it. */
  private forget(id: string): void {
    for (const key of [...this.positions.keys()]) if (key.endsWith(`\u0000${id}`)) this.positions.delete(key);
  }

  async reorderItems(folderId: string, ids: string[], before: string | null): Promise<void> {
    const folder = this.resolve(folderId);
    // Everything this view can place: its items and its direct subfolders, each view keeping its own order.
    const all = this.placeable(folderId, folder);
    const moving = new Set(ids);
    const rest = all.filter((e) => !moving.has(e.id));
    const at = before === null ? rest.length : rest.findIndex((e) => e.id === before);
    if (at < 0 || all.length - rest.length !== moving.size) throw new ApiError('invalid_request');
    rest.splice(at, 0, ...all.filter((e) => moving.has(e.id)));
    rest.forEach((e, position) => this.positions.set(this.placeKey(folderId, e.id), position));
    this.lastQuery = null;
  }

  /** Items and direct subfolders of a view in manual order: unplaced ones first, folders before items. */
  private placeable(folderId: string, folder: FolderRecord | 'root', deep = true): { id: string; folder: boolean }[] {
    const place = (id: string) => this.positions.get(this.placeKey(folderId, id)) ?? -1;
    const items = (deep || folder === 'root' ? this.subtreeItems(folder) : [...this.items(folder)]).map((i) => ({
      id: i.id,
      folder: false,
      modified: i.modified,
    }));
    const folders = folder === 'root' ? [] : folder.children.filter((f) => this.canEnter(f)).map((f) => ({ id: f.id, folder: true, modified: 0 }));
    return [...folders, ...items].sort((a, b) => place(a.id) - place(b.id) || +b.folder - +a.folder || b.modified - a.modified);
  }

  async folderSlots(viewId: string, deep: boolean): Promise<FolderSlot[]> {
    let items = 0;
    const slots: FolderSlot[] = [];
    for (const e of this.placeable(viewId, this.resolve(viewId), deep)) {
      if (e.folder) slots.push({ id: e.id, slot: items });
      else items++;
    }
    return slots;
  }

  async setItemTitle(id: string, title: string): Promise<string> {
    for (const items of this.itemCache.values()) {
      const item = items.find((i) => i.id === id);
      if (!item) continue;
      item.title = title.trim() || item.name.replace(/\.[^.]*$/, '');
      return item.title;
    }
    throw new ApiError('not_found');
  }

  private canEnter(folder: FolderRecord): boolean {
    return this.open.has(folder.zone) && (!folder.password || this.openFolders.has(folder.id));
  }

  /** Accessible folders only; anything else is treated as non-existent. */
  private find(id: string): FolderRecord | undefined {
    const walk = (list: FolderRecord[]): FolderRecord | undefined => {
      for (const folder of list) {
        if (!this.canEnter(folder)) continue;
        if (folder.id === id) return folder;
        const found = walk(folder.children);
        if (found) return found;
      }
      return undefined;
    };
    return walk(this.zones);
  }

  /** Finds a folder with its own lock whose zone is open (for unlockVault). */
  private findLockedFolder(id: string): FolderRecord | undefined {
    const walk = (list: FolderRecord[]): FolderRecord | undefined => {
      for (const folder of list) {
        if (folder.id === id && folder.password) return folder;
        if (!this.canEnter(folder)) continue;
        const found = walk(folder.children);
        if (found) return found;
      }
      return undefined;
    };
    return walk(this.zones.filter((z) => this.open.has(z.zone)));
  }

  private items(folder: FolderRecord): Item[] {
    let items = this.itemCache.get(folder.id);
    if (!items) {
      items = generateItems(folder.id, folder.name, folder.zone, folder.count);
      this.itemCache.set(folder.id, items);
    }
    return items;
  }

  /** The file, if it is in a folder that is open. */
  private findItem(id: string): Item | undefined {
    return this.subtreeItems('root').find((item) => item.id === id);
  }

  private isClosed(item: Item): boolean {
    return this.fileLocks.has(item.id) && !this.openFolders.has(item.id);
  }

  /** A file as it is listed: one that is locked says only what it may. */
  private listed = (item: Item): Item => {
    const lock = this.fileLocks.get(item.id);
    if (!lock) return item;
    const marks = { vault: true, sealed: true, nameHidden: lock.nameHidden, tagsHidden: lock.tagsHidden };
    if (this.openFolders.has(item.id)) return { ...item, ...marks };
    const { id, folderId, zone } = item;
    const [title, name] = lock.nameHidden ? ['', ''] : [item.title, item.name];
    return { id, folderId, zone, title, name, ...marks, kind: 'file', size: 0, modified: 0, tags: lock.tagsHidden ? [] : item.tags, width: 0, height: 0, locked: true };
  };

  private subtree(folder: FolderRecord | 'root'): FolderRecord[] {
    const under = (list: FolderRecord[]) => list.flatMap((child) => this.subtree(child));
    return folder === 'root' ? under(this.zones) : [folder, ...under(folder.children)];
  }

  private subtreeItems(folder: FolderRecord | 'root'): Item[] {
    const out: Item[] = [];
    const walk = (f: FolderRecord) => {
      if (!this.canEnter(f)) return;
      for (const item of this.items(f)) out.push(item);
      f.children.forEach(walk);
    };
    if (folder === 'root') this.zones.forEach(walk);
    else walk(folder);
    return out;
  }

  private resolve(folderId: string): FolderRecord | 'root' {
    if (folderId === 'root') return 'root';
    const folder = this.find(folderId);
    if (!folder) throw new Error('not_found');
    return folder;
  }

  private query(query: ItemQuery): Item[] {
    const folder = this.resolve(query.folderId);
    const key = JSON.stringify(query);
    if (this.lastQuery?.key === key) return this.lastQuery.items;
    const text = query.text.trim().toLowerCase();
    const filtering = text !== '' || query.tags.length > 0 || !!query.anyTags?.length;
    const hiddenKinds = query.hiddenKinds ?? [];
    const kindOf = (item: Item) => (item.kind === 'image' && /\.gif$/i.test(item.name) ? 'gif' : item.kind);
    // Tag names match ignoring case, like the service.
    const has = (item: Item, tag: string) => item.tags.some((x) => x.toLowerCase() === tag.toLowerCase());
    let items: Item[];
    // The root has no items of its own; looking under it shows what is open.
    if (!filtering && !query.deep) {
      items = folder === 'root' ? [] : [...this.items(folder)];
    } else {
      items = this.subtreeItems(folder).filter(
        (item) =>
          (text === '' ||
            item.title.toLowerCase().includes(text) ||
            item.name.toLowerCase().includes(text)) &&
          query.tags.every((f) => has(item, f.tag) !== f.exclude) &&
          (!query.anyTags?.length || query.anyTags.some((tag) => has(item, tag))),
      );
    }
    if (query.sort === 'manual') {
      // Unplaced items first (newest first), then the user's own order.
      const place = (i: Item) => this.positions.get(this.placeKey(query.folderId, i.id)) ?? -1;
      items.sort((a, b) => place(a) - place(b) || b.modified - a.modified);
    } else if (query.sort === 'shuffle') {
      const seed = query.seed ?? 0;
      items.sort((a, b) => shuffleKey(a.id, seed) - shuffleKey(b.id, seed) || a.id.localeCompare(b.id));
    } else {
      items.sort(COMPARE[query.sort]);
    }
    if (hiddenKinds.length > 0) items = items.filter((item) => !hiddenKinds.includes(kindOf(item)));
    this.lastQuery = { key, items };
    return items;
  }

  async getTree(): Promise<FolderNode[]> {
    const toNode = (f: FolderRecord, inside = false): FolderNode => {
      const enter = this.canEnter(f);
      const sealed = inside || f.zone !== 'public' || f.password !== undefined;
      return {
        id: f.id,
        name: f.zoneRoot || (f.nameHidden && !enter) ? '' : f.name,
        zone: f.zone,
        zoneRoot: f.zoneRoot,
        sealed,
        vault: f.password !== undefined,
        nameHidden: f.nameHidden ?? false,
        count: enter ? f.count : undefined,
        locked: !enter,
        openFiles: enter && this.items(f).some((item) => this.fileLocks.has(item.id) && !this.isClosed(item)),
        children: enter ? f.children.map((child) => toNode(child, sealed)) : [],
      };
    };
    // Hidden is only listed once revealed, like the service does (INV-S6);
    // the UI may list it locked itself (see the showHiddenZone setting).
    // Private is always listed.
    return this.zones.filter((z) => z.zone !== 'hidden' || this.open.has('hidden')).map((zone) => toNode(zone));
  }

  async listItems(query: ItemQuery, offset: number, limit: number): Promise<ItemPage> {
    await wait(LIST_DELAY_MS);
    const all = this.query(query);
    return { items: all.slice(offset, offset + limit).map(this.listed), total: all.length };
  }

  async listItemIds(query: ItemQuery): Promise<string[]> {
    await wait(LIST_DELAY_MS);
    return this.query(query).map((item) => item.id);
  }

  async listShapes(query: ItemQuery): Promise<Float32Array> {
    await wait(LIST_DELAY_MS);
    const items = this.query(query);
    const shapes = new Float32Array(items.length);
    items.forEach((item, i) => (shapes[i] = this.isClosed(item) ? 1 : item.height / item.width));
    return shapes;
  }

  /** Tags made or colored by hand; the rest exist because some item carries them. */
  private tagMeta = new Map<string, { color: string | null; kept: boolean; zones?: ZoneKind[] }>();

  private allItems(): Item[] {
    return this.subtreeItems('root');
  }

  private canonical(name: string): string {
    const wanted = name.trim().toLowerCase();
    const known = [...this.tagMeta.keys(), ...this.allItems().flatMap((i) => i.tags)];
    return known.find((t) => t.toLowerCase() === wanted) ?? name.trim();
  }

  private tagInfo(name: string): TagInfo {
    const count = this.allItems().filter((i) => i.tags.includes(name)).length;
    return { name, color: this.tagMeta.get(name)?.color ?? null, count, zones: this.tagMeta.get(name)?.zones ?? ['public'] };
  }

  private checkTag(name: string): string {
    // Lowercase, with a `_` for every run of spaces, as the service stores it.
    const clean = name.trim().toLowerCase().replace(/\s+/g, '_');
    if (clean === '' || clean.length > 64) throw new ApiError('invalid_name');
    return this.canonical(clean);
  }

  async listAllTags(): Promise<TagInfo[]> {
    const names = new Set<string>([...this.tagMeta.keys(), ...this.allItems().flatMap((i) => i.tags)]);
    return [...names].map((n) => this.tagInfo(n)).sort((a, b) => b.count - a.count || a.name.localeCompare(b.name));
  }

  async createTag(name: string): Promise<TagInfo> {
    const tag = this.checkTag(name);
    if (!this.tagMeta.has(tag)) {
      const used = this.allItems().some((i) => i.tags.includes(tag));
      this.tagMeta.set(tag, { color: used ? null : randomPastel(), kept: true });
    }
    return this.tagInfo(tag);
  }

  async tagItems(ids: string[], tags: string[]): Promise<number> {
    const names = tags.map((t) => this.checkTag(t));
    const wanted = new Set(ids);
    let touched = 0;
    const known = new Set(this.allItems().flatMap((i) => i.tags));
    for (const item of this.allItems().filter((i) => wanted.has(i.id))) {
      for (const tag of names) if (!item.tags.includes(tag)) item.tags = [...item.tags, tag];
      touched++;
    }
    for (const tag of names) {
      const fresh = !known.has(tag) && !this.tagMeta.has(tag);
      const meta = this.tagMeta.get(tag) ?? { color: fresh ? randomPastel() : null, kept: false };
      this.tagMeta.set(tag, { ...meta, kept: false });
    }
    this.lastQuery = null;
    return touched;
  }

  async untagItems(ids: string[], tag: string): Promise<string[]> {
    const name = this.checkTag(tag);
    const wanted = new Set(ids);
    for (const item of this.allItems().filter((i) => wanted.has(i.id))) item.tags = item.tags.filter((t) => t !== name);
    this.lastQuery = null;
    return this.listOrphanTags();
  }

  async tagCounts(ids: string[]): Promise<TagCounts> {
    const wanted = new Set(ids);
    const items = this.allItems().filter((i) => wanted.has(i.id));
    const counts = new Map<string, number>();
    for (const item of items) for (const tag of item.tags) counts.set(tag, (counts.get(tag) ?? 0) + 1);
    return { total: items.length, tags: [...counts].map(([name, count]) => ({ name, count })) };
  }

  async tagHolders(ids: string[], tag: string, has: boolean): Promise<string[]> {
    const name = this.checkTag(tag);
    const wanted = new Set(ids);
    return this.allItems()
      .filter((i) => wanted.has(i.id) && i.tags.includes(name) === has)
      .map((i) => i.id);
  }

  async renameTag(oldName: string, newName: string): Promise<TagInfo> {
    const from = this.checkTag(oldName);
    const into = this.checkTag(newName);
    for (const item of this.allItems()) {
      if (!item.tags.includes(from)) continue;
      item.tags = [...new Set(item.tags.map((t) => (t === from ? into : t)))];
    }
    const meta = this.tagMeta.get(from);
    if (meta) this.tagMeta.set(into, this.tagMeta.get(into) ?? meta);
    if (from !== into) this.tagMeta.delete(from);
    this.lastQuery = null;
    return this.tagInfo(into);
  }

  async deleteTag(name: string): Promise<void> {
    const tag = this.checkTag(name);
    for (const item of this.allItems()) item.tags = item.tags.filter((t) => t !== tag);
    this.tagMeta.delete(tag);
    this.lastQuery = null;
  }

  async listOrphanTags(): Promise<string[]> {
    const used = new Set(this.allItems().flatMap((i) => i.tags));
    return [...this.tagMeta].filter(([name, meta]) => !used.has(name) && !meta.kept).map(([name]) => name);
  }

  async keepTag(name: string): Promise<void> {
    const tag = this.checkTag(name);
    this.tagMeta.set(tag, { ...(this.tagMeta.get(tag) ?? { color: null }), kept: true });
  }

  async setTagColor(name: string, color: string | null): Promise<void> {
    const tag = this.checkTag(name);
    this.tagMeta.set(tag, { ...(this.tagMeta.get(tag) ?? { kept: false }), color });
  }

  async setTagZone(name: string, zone: ZoneKind, present: boolean): Promise<void> {
    const tag = this.checkTag(name);
    const meta = this.tagMeta.get(tag) ?? { color: null, kept: true };
    const unused = !this.tagMeta.has(tag) && !this.allItems().some((i) => i.tags.includes(tag));
    const zones = new Set<ZoneKind>(meta.zones ?? (unused ? [] : ['public']));
    if (present) zones.add(zone);
    else if (this.allItems().some((i) => i.tags.includes(tag) && i.zone === zone)) throw new ApiError('invalid_request');
    else zones.delete(zone);
    this.tagMeta.set(tag, { ...meta, zones: [...zones] });
  }

  async similarTags(name: string): Promise<string[]> {
    return similarTo(name, (await this.listAllTags()).map((t) => t.name));
  }

  async listTags(folderId: string): Promise<TagCount[]> {
    const counts = new Map<string, number>();
    for (const item of this.subtreeItems(this.resolve(folderId))) {
      for (const tag of item.tags) counts.set(tag, (counts.get(tag) ?? 0) + 1);
    }
    return [...counts].map(([tag, count]) => ({ tag, count })).sort((a, b) => b.count - a.count);
  }

  unlockZone(zone: 'private', password: string): Promise<boolean> {
    return constantTime(() => {
      const ok = (this.zonePasswords[zone] !== null && password === this.zonePasswords[zone]) || this.masterOpensSingle(password);
      if (ok) this.open.add(zone);
      if (ok) this.lastQuery = null;
      return ok;
    });
  }

  revealHidden(password: string): Promise<boolean> {
    return constantTime(() => {
      const ok = (this.zonePasswords.hidden !== null && password === this.zonePasswords.hidden) || this.masterOpensSingle(password);
      if (ok) this.open.add('hidden');
      if (ok) this.lastQuery = null;
      return ok;
    });
  }

  unlockVault(id: string, password: string): Promise<boolean> {
    return constantTime(() => {
      const own = this.findLockedFolder(id)?.password ?? (this.findItem(id) && this.fileLocks.get(id)?.password);
      const ok = own !== undefined && (own === password || this.masterOpensSingle(password));
      if (ok) this.openFolders.add(id);
      if (ok) this.lastQuery = null;
      return ok;
    });
  }

  async lockVault(id: string): Promise<void> {
    this.openFolders.delete(id);
    this.lastQuery = null;
  }

  async checkProtect(): Promise<TransferCheck> {
    return { needed: 0, missing: 0, blockedCount: 0, blocked: [] };
  }

  protect({ id, password, master, hideName, hideTags }: ProtectRequest): Promise<string | null> {
    return constantTime(() => {
      const folder = this.find(id);
      if (folder ? folder.zoneRoot || folder.password : !this.findItem(id) || this.fileLocks.has(id)) throw new ApiError('invalid_request');
      if (master !== this.masterPassword) return null;
      return this.runJob('protect', id, [
        () => {
          this.openFolders.add(id);
          if (folder) {
            Object.assign(folder, { password, nameHidden: hideName });
            this.sealItems(folder);
          } else this.fileLocks.set(id, { password, nameHidden: hideName, tagsHidden: hideTags });
          return true;
        },
      ]);
    });
  }

  async unprotect(id: string): Promise<string> {
    const folder = this.find(id);
    if (!folder?.password && !this.openLock(id)) throw new ApiError('not_found');
    return this.runJob('unprotect', id, [
      () => {
        this.fileLocks.delete(id);
        if (!folder) return true;
        folder.password = undefined;
        folder.nameHidden = false;
        this.sealItems(folder);
        return true;
      },
    ]);
  }

  /** What a file with a password keeps to itself; nothing while it is closed. */
  private openLock(id: string): FileLock | undefined {
    return this.openFolders.has(id) && this.findItem(id) ? this.fileLocks.get(id) : undefined;
  }

  /** Files are encrypted by the zone they are in or by any folder around them with a password. */
  private sealItems(top: FolderRecord): void {
    for (const folder of this.subtree(top)) {
      const sealed = folder.zone !== 'public' || this.subtree('root').some((f) => f.password !== undefined && this.contains(f, folder.id));
      for (const item of this.items(folder)) item.sealed = sealed;
    }
    this.lastQuery = null;
  }

  async setHidden(id: string, { name, tags }: { name?: boolean; tags?: boolean }): Promise<void> {
    const folder = this.find(id);
    const lock = folder?.password ? folder : this.openLock(id);
    if (!lock) throw new ApiError('not_found');
    if (name !== undefined) lock.nameHidden = name;
    if (tags !== undefined && 'tagsHidden' in lock) lock.tagsHidden = tags;
  }

  changeVaultPassword(id: string, current: string, next: string): Promise<boolean> {
    return constantTime(() => {
      const folder = this.find(id);
      const lock = folder?.password ? folder : this.openLock(id);
      const ok = lock?.password !== undefined && (current === lock.password || current === this.masterPassword);
      if (ok) lock.password = next;
      return ok;
    });
  }

  changeMasterPassword(oldPassword: string, newPassword: string): Promise<boolean> {
    return constantTime(() => {
      const ok = oldPassword === this.masterPassword;
      if (ok) this.masterPassword = newPassword;
      return ok;
    });
  }

  changeZonePassword(zone: 'private' | 'hidden', current: string, next: string | null): Promise<boolean> {
    return constantTime(() => {
      const ok = current === this.zonePasswords[zone] || current === this.masterPassword;
      if (ok) this.zonePasswords[zone] = next;
      return ok;
    });
  }

  private protection: ProtectedSettings = { masterUnlocksSingle: true, lockOnSleep: true, lockOnScreenLock: true };
  /** Whether `password` is the master one, and may open a single zone. */
  private masterOpensSingle(password: string): boolean {
    return this.protection.masterUnlocksSingle && this.masterPassword !== null && password === this.masterPassword;
  }

  async protectedSettings(): Promise<ProtectedSettings> {
    return { ...this.protection };
  }

  async setProtectedSettings(change: Partial<ProtectedSettings>): Promise<void> {
    Object.assign(this.protection, change);
  }

  unlockWithMaster(password: string): Promise<boolean> {
    return constantTime(() => {
      const ok = this.masterPassword !== null && password === this.masterPassword;
      if (ok) {
        this.open = new Set(['public', 'private', 'hidden']);
        const walk = (list: FolderRecord[]) =>
          list.forEach((f) => {
            if (f.password) this.openFolders.add(f.id);
            walk(f.children);
          });
        walk(this.zones);
        this.lastQuery = null;
      }
      return ok;
    });
  }

  async lockZone(zone: ZoneKind): Promise<void> {
    if (zone === 'public') return;
    this.open.delete(zone);
    this.itemCache.clear();
    this.lastQuery = null;
    for (const id of this.openFolders) {
      const isFile = [...this.itemCache.values()].some((items) => items.some((item) => item.id === id && item.zone === zone));
      if (isFile || this.zones.find((z) => z.zone === zone && this.contains(z, id))) this.openFolders.delete(id);
    }
  }

  async reportActivity(): Promise<void> {}

  async lockAll(): Promise<void> {
    this.open = new Set(['public']);
    this.openFolders.clear();
    this.itemCache.clear();
    this.lastQuery = null;
  }

  private contains(folder: FolderRecord, id: string): boolean {
    return folder.id === id || folder.children.some((c) => this.contains(c, id));
  }
}
