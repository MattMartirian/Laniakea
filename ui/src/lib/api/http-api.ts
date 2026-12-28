/**
 * Client for the Laniakea service. The page is served by the service itself,
 * so every call is same-origin and the session cookie goes along on its own
 * (it is HttpOnly: scripts never see it).
 */
import { thumbVersions } from '../state/thumbversion.svelte';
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
  type ProtectRequest,
  type TagSyncMode,
  type SetupRequest,
  type TagCount,
  type TagCounts,
  type TagInfo,
  type TrashEntry,
  type ViewChange,
  type ZoneKind,
  type ZoneRef,
  type ExifEntry,
  type AudioInfo,
  type BackupInfo,
  type BackupParts,
  type BackupProgress,
  type RestoreTarget,
  type VideoMark,
} from './types';

async function call<T>(method: 'GET' | 'POST', path: string, body?: unknown): Promise<T> {
  const response = await fetch(`/api${path}`, {
    method,
    headers: body === undefined ? undefined : { 'Content-Type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
    cache: 'no-store',
  });
  if (!response.ok) {
    const code = await response
      .json()
      .then((data: { error?: string }) => data.error)
      .catch(() => undefined);
    throw new ApiError(code ?? `http_${response.status}`);
  }
  return response.json() as Promise<T>;
}

const get = <T>(path: string) => call<T>('GET', path);
const post = <T>(path: string, body: unknown = {}) => call<T>('POST', path, body);
const unlock = (zone: ZoneRef, password: string) =>
  post<{ ok: boolean }>('/unlock', { zone, password }).then((r) => r.ok);
/** How the service names the zone of a folder with a password of its own. */
const vault = (id: string): ZoneRef => `vault:${id}`;

export class HttpApi implements LibraryApi {
  status(): Promise<LibraryStatus> {
    return get('/status');
  }

  async chooseLibrary(path: string): Promise<string> {
    return (await post<{ library: string }>('/library', { path })).library;
  }

  setupCheck(path: string): Promise<FolderCheck> {
    return post('/setup/check', { path });
  }

  async setupLibrary(request: SetupRequest): Promise<string> {
    return (await post<{ library: string }>('/setup', request)).library;
  }

  createBackup(path: string, password: string, parts: BackupParts, window: string): Promise<boolean> {
    return post<{ ok: boolean }>('/backup', { path, password, parts, window }).then((r) => r.ok);
  }

  inspectBackup(path: string, password: string): Promise<BackupInfo | null> {
    return post<{ info: BackupInfo | null }>('/backup/inspect', { path, password }).then((r) => r.info);
  }

  restoreBackup(path: string, password: string, target: RestoreTarget): Promise<boolean> {
    return post<{ ok: boolean }>('/backup/restore', { path, password, ...target }).then((r) => r.ok);
  }

  backupProgress(): Promise<BackupProgress | null> {
    return get('/backup');
  }

  async cancelBackup(): Promise<void> {
    await post('/backup/cancel');
  }

  async dismissBackup(): Promise<void> {
    await post('/backup/dismiss');
  }

  async scan(): Promise<void> {
    await post('/scan');
  }

  thumbUrl(item: Item): string | null {
    if ((item.kind !== 'image' && item.kind !== 'video' && item.kind !== 'audio') || item.missing) return null;
    // The address changes with the file (its time and size) and with a thumbnail replaced by hand, so the
    // picture on screen is never older than the file. The service lets nothing be cached on disk.
    const replaced = thumbVersions[item.id] ?? 0;
    return `/api/items/${encodeURIComponent(item.id)}/thumb?v=${item.modified.toString(36)}-${item.size.toString(36)}-${replaced}`;
  }

  /** The file, or for a TIFF (which a browser cannot draw) the picture the media worker makes of it. */
  fileUrl(item: Item): string | null {
    if ((item.kind !== 'image' && item.kind !== 'video' && item.kind !== 'audio') || item.missing) return null;
    const route = item.kind === 'image' && /\.tiff?$/i.test(item.name) ? 'preview' : 'file';
    return `/api/items/${encodeURIComponent(item.id)}/${route}`;
  }

  async createFolder(parentId: string, name: string): Promise<string> {
    return (await post<{ id: string }>('/folders', { parentId, name })).id;
  }

  async renameFolder(id: string, name: string): Promise<void> {
    await post(`/folders/${encodeURIComponent(id)}/rename`, { name });
  }

  checkImport(folderId: string, paths: string[], mode: ImportMode): Promise<TransferCheck> {
    return post('/jobs/import/check', { folderId, paths, mode });
  }

  async startImport(folderId: string, paths: string[], mode: ImportMode, leaveOut: boolean): Promise<string> {
    return (await post<{ id: string }>('/jobs/import', { folderId, paths, mode, leaveOut })).id;
  }

  takeCutTransfers(): Promise<CutTransfer[]> {
    return post('/jobs/cut', {});
  }

  async startDelete(itemIds: string[], folderIds: string[]): Promise<string> {
    return (await post<{ id: string }>('/jobs/delete', { itemIds, folderIds })).id;
  }

  async startExport(itemIds: string[], path: string): Promise<string> {
    return (await post<{ id: string }>('/jobs/export', { itemIds, path })).id;
  }

  listTrash(zone: ZoneKind): Promise<TrashEntry[]> {
    return get(`/trash?zone=${zone}`);
  }

  trashThumbUrl(entry: TrashEntry): string | null {
    return entry.kind === 'item' && !entry.vault ? `/api/trash/thumb?zone=${entry.zone}&id=${encodeURIComponent(entry.id)}` : null;
  }

  async restoreTrash(zone: ZoneKind, id: string): Promise<void> {
    await post('/trash/restore', { zone, id });
  }

  async purgeTrash(zone: ZoneKind, id: string): Promise<void> {
    await post('/trash/purge', { zone, id });
  }

  async emptyTrash(zone: ZoneKind): Promise<number> {
    return (await post<{ purged: number }>('/trash/empty', { zone })).purged;
  }

  async tagSync(): Promise<TagSyncMode> {
    return (await get<{ tagSync?: TagSyncMode }>('/status')).tagSync ?? 'auto';
  }

  async setTagSync(mode: TagSyncMode): Promise<void> {
    await post('/tags/sync-mode', { mode });
  }

  pendingTagRenames(): Promise<PendingTagRename[]> {
    return get('/tags/pending');
  }

  async resolveTagRename(zone: ZoneRef, id: string, join: boolean): Promise<void> {
    await post('/tags/pending/resolve', { zone, id, join });
  }

  async deletePolicy(): Promise<DeletePolicy> {
    const status = await get<{ permanentDelete?: Partial<DeletePolicy> }>('/status');
    return { public: false, private: false, hidden: false, ...status.permanentDelete };
  }

  async setDeletePolicy(zone: ZoneKind, on: boolean): Promise<void> {
    await post('/delete-policy', { zone, on });
  }

  async reveal(id: string, folder: boolean): Promise<void> {
    await post('/reveal', { id, folder });
  }

  listJobs(): Promise<Job[]> {
    return get('/jobs');
  }

  async orderJob(id: string, order: JobOrder): Promise<boolean> {
    return (await post<{ ok: boolean }>(`/jobs/${order}`, { id })).ok;
  }

  listViews(): Promise<FolderView[]> {
    return get('/views');
  }

  async setViews(changes: ViewChange[]): Promise<void> {
    await post('/views', { changes });
  }

  checkMove(what: MoveSource, folderId: string): Promise<TransferCheck> {
    return post('/jobs/move/check', { ...what, folderId });
  }

  startMove(what: MoveSource, folderId: string, leaveOut: boolean): Promise<MoveStart> {
    return post('/jobs/move', { ...what, folderId, leaveOut });
  }

  moveResult(id: string): Promise<MoveResult> {
    return post('/jobs/move/result', { id });
  }

  async undoMove(done: MoveResult): Promise<string> {
    const byZone = new Map<ZoneRef, Set<string>>();
    for (const moved of [...done.items, ...done.folders]) {
      if (moved.newTags.length === 0) continue;
      const names = byZone.get(moved.toZone) ?? new Set<string>();
      moved.newTags.forEach((tag) => names.add(tag));
      byZone.set(moved.toZone, names);
    }
    const back = (moved: MovedItem) => ({ id: moved.to, folderId: moved.fromFolder });
    const body = {
      items: done.items.map(back),
      folders: done.folders.map(back),
      newTags: [...byZone].map(([zone, names]) => ({ zone, names: [...names] })),
    };
    return (await post<{ id: string }>('/jobs/move/undo', body)).id;
  }

  async reorderItems(folderId: string, ids: string[], before: string | null): Promise<void> {
    await post('/items/reorder', { folderId, ids, before });
  }

  async folderSlots(viewId: string, deep: boolean): Promise<FolderSlot[]> {
    return (await post<{ slots: FolderSlot[] }>('/folders/slots', { viewId, deep })).slots;
  }

  async setVideoMeta(id: string, meta: { width: number; height: number; duration: number }): Promise<void> {
    await post(`/items/${encodeURIComponent(id)}/video-meta`, { width: meta.width, height: meta.height, durationMs: meta.duration });
  }

  resume(id: string): Promise<{ following: boolean; atMs: number }> {
    return get(`/items/${encodeURIComponent(id)}/resume`);
  }

  async eq(id: string): Promise<unknown | null> {
    const r = await get<{ settings: unknown | null }>(`/items/${encodeURIComponent(id)}/eq`);
    return r.settings ?? null;
  }

  async setEq(id: string, settings: unknown | null): Promise<void> {
    await post(`/items/${encodeURIComponent(id)}/eq`, { settings });
  }

  async setResume(id: string, following: boolean, atMs?: number): Promise<void> {
    await post(`/items/${encodeURIComponent(id)}/resume`, { following, atMs: atMs === undefined ? null : Math.round(atMs) });
  }

  async setAudioMeta(id: string, durationMs: number): Promise<void> {
    await post(`/items/${encodeURIComponent(id)}/audio-meta`, { durationMs });
  }

  async setThumbnail(id: string, frame: Blob): Promise<void> {
    const response = await fetch(`/api/items/${encodeURIComponent(id)}/thumb`, {
      method: 'POST',
      headers: { 'Content-Type': frame.type || 'image/jpeg' },
      body: frame,
      cache: 'no-store',
    });
    if (!response.ok) {
      const code = await response.json().then((d: { error?: string }) => d.error).catch(() => undefined);
      throw new ApiError(code ?? `http_${response.status}`);
    }
  }

  restoreThumbnail(id: string): Promise<void> {
    return post(`/items/${encodeURIComponent(id)}/thumb/undo`).then(() => undefined);
  }

  async itemExif(id: string): Promise<ExifEntry[]> {
    return (await get<{ entries: ExifEntry[] }>(`/items/${encodeURIComponent(id)}/exif`)).entries;
  }

  async audioInfo(id: string): Promise<AudioInfo> {
    const r = await get<{
      duration_ms: number | null;
      sample_rate: number | null;
      channels: number | null;
      bitrate_kbps: number | null;
      bit_depth: number | null;
      format: string;
      tags: AudioInfo['tags'];
      has_cover: boolean;
      peaks: number[];
      waveform: { coarse: number[]; fine: number[] } | null;
      spectrogram: {
        cols: number;
        bands: number;
        min_hz: number;
        max_hz: number;
        floor_db: number;
        ceil_db: number;
        data: number[];
      } | null;
    }>(`/items/${encodeURIComponent(id)}/audio-info`);
    return {
      durationMs: r.duration_ms,
      sampleRate: r.sample_rate,
      channels: r.channels,
      bitrateKbps: r.bitrate_kbps,
      bitDepth: r.bit_depth,
      format: r.format,
      tags: r.tags,
      hasCover: r.has_cover,
      peaks: r.peaks,
      waveform: r.waveform,
      spectrogram: r.spectrogram && {
        cols: r.spectrogram.cols,
        bands: r.spectrogram.bands,
        minHz: r.spectrogram.min_hz,
        maxHz: r.spectrogram.max_hz,
        floorDb: r.spectrogram.floor_db,
        ceilDb: r.spectrogram.ceil_db,
        data: r.spectrogram.data,
      },
    };
  }

  async listMarks(id: string): Promise<VideoMark[]> {
    return (await get<{ marks: VideoMark[] }>(`/items/${encodeURIComponent(id)}/marks`)).marks;
  }

  addMark(id: string, atMs: number, name: string): Promise<VideoMark> {
    return post<VideoMark>(`/items/${encodeURIComponent(id)}/marks`, { atMs: Math.round(atMs), name });
  }

  async renameMark(id: string, markId: number, name: string): Promise<void> {
    await post(`/items/${encodeURIComponent(id)}/marks/${markId}/rename`, { name });
  }

  async deleteMark(id: string, markId: number): Promise<void> {
    await post(`/items/${encodeURIComponent(id)}/marks/${markId}/delete`, {});
  }

  async setItemTitle(id: string, title: string): Promise<string> {
    return (await post<{ title: string }>(`/items/${encodeURIComponent(id)}/title`, { title })).title;
  }

  getTree(): Promise<FolderNode[]> {
    return get('/tree');
  }

  listItems(query: ItemQuery, offset: number, limit: number): Promise<ItemPage> {
    return post('/items/list', { query, offset, limit });
  }

  listItemIds(query: ItemQuery): Promise<string[]> {
    return post('/items/ids', { query });
  }

  async listShapes(query: ItemQuery): Promise<Float32Array> {
    return Float32Array.from(await post<number[]>('/items/shapes', { query }));
  }

  listTags(folderId: string): Promise<TagCount[]> {
    return get(`/tags?folder=${encodeURIComponent(folderId)}`);
  }

  listAllTags(): Promise<TagInfo[]> {
    return get('/tags/all');
  }

  createTag(name: string): Promise<TagInfo> {
    return post('/tags', { name });
  }

  async tagItems(ids: string[], tags: string[]): Promise<number> {
    const reply = await post<{ tagged: number }>('/tags/assign', { ids, tags });
    return reply.tagged;
  }

  async untagItems(ids: string[], tag: string): Promise<string[]> {
    const reply = await post<{ orphans: string[] }>('/tags/remove', { ids, tag });
    return reply.orphans;
  }

  tagCounts(ids: string[]): Promise<TagCounts> {
    return post('/tags/of', { ids });
  }

  async tagHolders(ids: string[], tag: string, has: boolean): Promise<string[]> {
    const reply = await post<{ ids: string[] }>('/tags/holders', { ids, tag, has });
    return reply.ids;
  }

  renameTag(oldName: string, newName: string): Promise<TagInfo> {
    return post('/tags/rename', { old: oldName, new: newName });
  }

  async deleteTag(name: string): Promise<void> {
    await post('/tags/delete', { name });
  }

  listOrphanTags(): Promise<string[]> {
    return get('/tags/orphans');
  }

  async keepTag(name: string): Promise<void> {
    await post('/tags/keep', { name });
  }

  async setTagColor(name: string, color: string | null): Promise<void> {
    await post('/tags/color', { name, color });
  }

  async setTagZone(name: string, zone: ZoneKind, present: boolean): Promise<void> {
    await post('/tags/zone', { name, zone, present });
  }

  similarTags(name: string): Promise<string[]> {
    return post('/tags/similar', { name });
  }

  // The key guardian checks the password (the zone's own, or the master when the setting allows it). The
  // zones stay empty until their encrypted index exists. Every attempt takes the same fixed time.
  unlockZone(zone: 'private', password: string): Promise<boolean> {
    return unlock(zone, password);
  }

  revealHidden(password: string): Promise<boolean> {
    return unlock('hidden', password);
  }

  unlockVault(id: string, password: string): Promise<boolean> {
    return unlock(vault(id), password);
  }

  async lockVault(id: string): Promise<void> {
    await post('/lock', { zone: vault(id) });
  }

  checkProtect(id: string): Promise<TransferCheck> {
    return post('/vaults/check', { id });
  }

  async protect(request: ProtectRequest): Promise<string | null> {
    const reply = await post<{ ok: true; id: string } | { ok: false }>('/vaults/protect', request);
    return reply.ok ? reply.id : null;
  }

  async unprotect(id: string, leaveOut: boolean): Promise<string> {
    return (await post<{ id: string }>('/vaults/unprotect', { id, leaveOut })).id;
  }

  async setHidden(id: string, what: { name?: boolean; tags?: boolean }): Promise<void> {
    await post('/vaults/hide', { id, ...what });
  }

  changeVaultPassword(id: string, current: string, next: string): Promise<boolean> {
    return post<{ ok: boolean }>('/protected/zone-password', { zone: vault(id), current, new: next }).then((r) => r.ok);
  }

  async lockZone(zone: ZoneKind): Promise<void> {
    await post('/lock', { zone });
  }

  changeMasterPassword(oldPassword: string, newPassword: string): Promise<boolean> {
    return post<{ ok: boolean }>('/protected/master-password', { old: oldPassword, new: newPassword }).then((r) => r.ok);
  }

  changeZonePassword(zone: 'private' | 'hidden', current: string, next: string | null): Promise<boolean> {
    return post<{ ok: boolean }>('/protected/zone-password', { zone, current, new: next }).then((r) => r.ok);
  }

  unlockWithMaster(password: string): Promise<boolean> {
    return post<{ ok: boolean }>('/unlock-all', { password }).then((r) => r.ok);
  }

  protectedSettings(): Promise<ProtectedSettings> {
    return get('/protected/settings');
  }

  async setProtectedSettings(change: Partial<ProtectedSettings>): Promise<void> {
    await post('/protected/settings', change);
  }

  async lockAll(): Promise<void> {
    await post('/lock');
  }

  async reportActivity(minutes: number): Promise<void> {
    await post('/activity', { minutes });
  }
}
