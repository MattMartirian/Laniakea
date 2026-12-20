/** Shapes the UI expects from the service. The mock implements the same contract. */

export type ZoneKind = 'public' | 'private' | 'hidden';
export type ItemKind = 'image' | 'video' | 'audio' | 'link' | 'note' | 'pdf';

export interface FolderNode {
  id: string;
  name: string;
  zone: ZoneKind;
  /** Top-level node of a zone; its label comes from the translations. */
  zoneRoot: boolean;
  /** Direct items. Undefined while the folder is locked (never leak counts). */
  count?: number;
  /** Folder with its own password, still closed in this session. */
  locked: boolean;
  children: FolderNode[];
}

export interface Item {
  id: string;
  /** Display title (what cards show). */
  title: string;
  /** File name with extension. */
  name: string;
  kind: ItemKind;
  size: number;
  /** Unix time in milliseconds. */
  modified: number;
  tags: string[];
  /** Pixel size of the content or its preview; masonry keeps this aspect ratio. */
  width: number;
  height: number;
  /** Site a link or download came from. */
  source?: string;
}

export interface TagFilter {
  tag: string;
  exclude: boolean;
}

export type SortKey = 'newest' | 'oldest' | 'name' | 'size';

export interface ItemQuery {
  folderId: string;
  text: string;
  tags: TagFilter[];
  sort: SortKey;
}

export interface ItemPage {
  items: Item[];
  total: number;
}

export interface TagCount {
  tag: string;
  count: number;
}

export interface LibraryApi {
  /** Zones visible to this session: Public always, Private (maybe locked), Hidden only when open. */
  getTree(): Promise<FolderNode[]>;
  /** Items of a folder (direct) or of its subtree when text or tags are set. */
  listItems(query: ItemQuery, offset: number, limit: number): Promise<ItemPage>;
  listItemIds(query: ItemQuery): Promise<string[]>;
  /**
   * Height / width of every matching item, in query order. Lets masonry lay
   * out a whole folder up front while item details still load by page.
   */
  listShapes(query: ItemQuery): Promise<Float32Array>;
  listTags(folderId: string): Promise<TagCount[]>;
  unlockZone(zone: 'private', password: string): Promise<boolean>;
  /** Same work and same answer shape whether or not a hidden zone exists (INV-S6). */
  revealHidden(password: string): Promise<boolean>;
  unlockFolder(folderId: string, password: string): Promise<boolean>;
  lockZone(zone: ZoneKind): Promise<void>;
  /** Whether an optional master password exists (GDD 5.3, master key M). */
  hasMaster(): Promise<boolean>;
  /**
   * Creates the master password. The master key must wrap every zone key, so
   * every protected zone has to be open in this session first.
   */
  setMaster(password: string): Promise<'ok' | 'zones_locked'>;
  removeMaster(password: string): Promise<boolean>;
  /** Opens every protected zone and folder at once. Fixed duration. */
  unlockWithMaster(password: string): Promise<boolean>;
  lockAll(): Promise<void>;
}
