/**
 * Client for the Laniakea service. The page is served by the service itself,
 * so every call is same-origin and the session cookie goes along on its own
 * (it is HttpOnly: scripts never see it).
 */
import {
  ApiError,
  type FolderNode,
  type Job,
  type ImportMode,
  type Item,
  type ItemPage,
  type ItemQuery,
  type LibraryApi,
  type LibraryStatus,
  type TagCount,
  type ZoneKind,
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
const unlock = () => post<{ ok: boolean }>('/unlock').then((r) => r.ok);

export class HttpApi implements LibraryApi {
  status(): Promise<LibraryStatus> {
    return get('/status');
  }

  async chooseLibrary(path: string): Promise<string> {
    return (await post<{ library: string }>('/library', { path })).library;
  }

  async scan(): Promise<void> {
    await post('/scan');
  }

  thumbUrl(item: Item): string | null {
    return item.kind === 'image' && !item.missing ? `/api/items/${encodeURIComponent(item.id)}/thumb` : null;
  }

  fileUrl(item: Item): string | null {
    return item.kind === 'image' && !item.missing ? `/api/items/${encodeURIComponent(item.id)}/file` : null;
  }

  async createFolder(parentId: string, name: string): Promise<string> {
    return (await post<{ id: string }>('/folders', { parentId, name })).id;
  }

  async renameFolder(id: string, name: string): Promise<void> {
    await post(`/folders/${encodeURIComponent(id)}/rename`, { name });
  }

  async startImport(folderId: string, paths: string[], mode: ImportMode): Promise<string> {
    return (await post<{ id: string }>('/jobs/import', { folderId, paths, mode })).id;
  }

  async startDelete(itemIds: string[], folderIds: string[]): Promise<string> {
    return (await post<{ id: string }>('/jobs/delete', { itemIds, folderIds })).id;
  }

  listJobs(): Promise<Job[]> {
    return get('/jobs');
  }

  async moveItems(ids: string[], folderId: string): Promise<number> {
    return (await post<{ moved: number }>('/items/move', { ids, folderId })).moved;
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

  // Protected zones arrive with encryption (0.2, 0.3). The service answers
  // every unlock with "no" after the same fixed delay as a real attempt.
  unlockZone(_zone: 'private', _password: string): Promise<boolean> {
    return unlock();
  }

  revealHidden(_password: string): Promise<boolean> {
    return unlock();
  }

  unlockFolder(_folderId: string, _password: string): Promise<boolean> {
    return unlock();
  }

  async lockZone(_zone: ZoneKind): Promise<void> {
    await post('/lock');
  }

  async hasMaster(): Promise<boolean> {
    return false;
  }

  async setMaster(_password: string): Promise<'ok' | 'zones_locked'> {
    return 'zones_locked';
  }

  removeMaster(_password: string): Promise<boolean> {
    return unlock();
  }

  unlockWithMaster(_password: string): Promise<boolean> {
    return unlock();
  }

  async lockAll(): Promise<void> {
    await post('/lock');
  }
}
