/** Shapes the UI expects from the service. The mock implements the same contract. */

export type ZoneKind = 'public' | 'private' | 'hidden';
/** A zone, or a folder or a file with a password of its own, which is one too for the service. */
export type ZoneRef = ZoneKind | `vault:${string}`;
export type ItemKind = 'image' | 'video' | 'audio' | 'link' | 'note' | 'pdf' | 'file';

export interface FolderNode {
  id: string;
  /** Empty while the name is hidden and the folder locked. */
  name: string;
  /** The zone it is seen in. */
  zone: ZoneKind;
  /** Top-level node of a zone; its label comes from the translations. */
  zoneRoot: boolean;
  /** What it holds is encrypted: it is in a protected zone, or in a folder with a password of its own. */
  sealed: boolean;
  /** It has a password of its own. */
  vault: boolean;
  /** Its name is only shown while it is unlocked. */
  nameHidden: boolean;
  /** Direct items. Undefined while the folder is locked (never leak counts). */
  count?: number;
  /** A protected zone, or a folder with its own password, still closed in this session. */
  locked: boolean;
  /** One of the files it lists has a password of its own and is open. */
  openFiles?: boolean;
  children: FolderNode[];
}

/** One line of a photo's camera data. `key` names the tag (the interface words it); `value` is ready text. */
export interface ExifEntry {
  key: string;
  value: string;
}

/** One line of a song's tags. `key` is a short name (`title`, `artist`, ...) or the tag's own; `common` marks the few shown by default. */
export interface AudioTag {
  key: string;
  value: string;
  common: boolean;
}

/** What a song says about itself and how it looks, read by the media worker. Missing facts are null or empty. */
export interface AudioInfo {
  durationMs: number | null;
  sampleRate: number | null;
  channels: number | null;
  bitrateKbps: number | null;
  bitDepth: number | null;
  format: string;
  tags: AudioTag[];
  hasCover: boolean;
  /** The loudness over time, 0 to 255 each; empty when the song could not be decoded. */
  peaks: number[];
  /**
   * How strong each band is over time: `cols` columns of `bands` values, 0 to 255, low to high. The bands are
   * spread on a log scale from `minHz` to `maxHz`; 255 is `ceilDb` and 0 is `floorDb`.
   */
  /**
   * The real waveform: `[low, high, low, high, ...]` per bucket as -127 to 127, scaled so the loudest sample of the
   * song is full height. `coarse` is for the overview, `fine` for the close-up; null when it could not be decoded.
   */
  waveform: { coarse: number[]; fine: number[] } | null;
  spectrogram: {
    cols: number;
    bands: number;
    minHz: number;
    maxHz: number;
    floorDb: number;
    ceilDb: number;
    data: number[];
  } | null;
}

/** A moment the user marked in a video ("something happened here"). */
export interface VideoMark {
  id: number;
  /** Where in the video, in milliseconds. */
  atMs: number;
  /** What the user called it; empty until they do. */
  name: string;
}

export interface Item {
  id: string;
  /** The folder that holds it. */
  folderId: string;
  /** The root lists items of several zones together. */
  zone: ZoneKind;
  /** It is encrypted. In Public that means it has a password of its own, or is in a folder that does. */
  sealed: boolean;
  /** It has a password of its own. */
  vault?: boolean;
  /** It does, and it is closed in this session: of the rest only the name and the tags are told, unless they are hidden. */
  locked?: boolean;
  /** Its name, and its tags, are only shown while it is unlocked. */
  nameHidden?: boolean;
  tagsHidden?: boolean;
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
  /** Length of a video in milliseconds, once the player has seen it. */
  duration?: number;
  /** Site a link or download came from. */
  source?: string;
  /** The file is gone from disk; shown in red (GDD 5.5). */
  missing?: boolean;
}

export interface TagFilter {
  tag: string;
  exclude: boolean;
  /** Part of an "or" group: the item needs at least one of the tags marked this way. */
  any?: boolean;
}

export type SortKey = 'newest' | 'oldest' | 'name' | 'size' | 'manual';

export interface ItemQuery {
  folderId: string;
  /** Also list the items of the folders under this one. */
  deep?: boolean;
  text: string;
  tags: TagFilter[];
  /** Items that have at least one of these tags (an "or" group). */
  anyTags?: string[];
  /** Kinds of file to leave out (`image`, `gif`, `video`, `audio`). */
  hiddenKinds?: string[];
  /** `shuffle` is a random order that holds still for its `seed`; it is never stored with a folder. */
  sort: SortKey | 'shuffle';
  seed?: number;
}

export interface ItemPage {
  items: Item[];
  total: number;
}

/** A tag as the user manages it. */
/** What a set of items has, tag by tag: `count` of the `total` items carry it. */
export interface TagCounts {
  total: number;
  tags: { name: string; count: number }[];
}

export interface TagInfo {
  name: string;
  color: string | null;
  /** Files that carry it. */
  count: number;
  /** The zones, among the ones this session can read, whose index holds this tag. */
  zones: ZoneKind[];
}

export interface TagCount {
  tag: string;
  count: number;
}

/** Where the library lives. `library` is null until the user picks a folder. */
/** What the first-run wizard may ask about a folder before using it. */
export interface FolderCheck {
  /** Empty, not there yet, or an unfinished library of ours. */
  empty: boolean;
  writable: boolean;
  enoughSpace: boolean;
  freeBytes: number;
}

/** What the first-run wizard sends to create the library. Passwords are sent once and never stored by the UI. */
export interface SetupRequest {
  path: string;
  masterPassword: string;
  /** A password of its own for Private; absent means the master opens it. */
  privatePassword?: string;
  hiddenPassword?: string;
  masterUnlocksSingle: boolean;
}

/** What a zone gives to a backup. Its files need its structure. */
export interface BackupZone {
  structure: boolean;
  files: boolean;
}

export interface BackupParts {
  settings: boolean;
  public: BackupZone;
  private: BackupZone;
  hidden: BackupZone;
}

/** What a backup says it holds. */
export interface BackupInfo {
  parts: BackupParts;
  /** Milliseconds since 1970. */
  created: number;
  files: number;
  bytes: number;
}

/** What joining a backup to the current library did, in files. */
export interface BackupMerged {
  added: number;
  /** Of the added ones, those that got a number because another file had their name. */
  renamed: number;
  /** Already there, so left alone. */
  same: number;
  failed: number;
}

/**
 * Where a restored library goes: an empty folder, or the current library, which it joins or takes the place of. Those two
 * need the master password of the current library; without it, the one of the backup is tried.
 */
export type RestoreTarget = { into: 'folder'; folder: string | null } | { into: 'merge' | 'replace'; currentPassword: string | null };

/** A backup or a restore under way, or how the last one ended. */
export interface BackupProgress {
  restore: boolean;
  step: 'copying' | 'checking' | 'restoring' | 'merging';
  total: number;
  done: number;
  finished: boolean;
  /** Error code when it ended without doing it. */
  error: string | null;
  /** Files that could not be read. */
  unread: string[];
  /** The window's settings a restore brought back, as they were saved. */
  window: string | null;
  /** Set when a backup joined the current library. */
  merged: BackupMerged | null;
}

export interface LibraryStatus {
  library: string | null;
  /** Where the library was, when it could not be opened from there: it moved, or its drive is not connected. */
  lost?: string | null;
  /** The library has its master password: first-run setup is done. */
  setUp: boolean;
  defaultLibrary: string;
  /** The portable program: its library is always the one beside it. */
  portable?: boolean;
}

/** What a move did to one item, or to a folder with everything in it. Between zones the id changes. */
export interface MovedItem {
  from: string;
  to: string;
  fromZone: ZoneRef;
  toZone: ZoneRef;
  /** The folder it was in, to put it back. */
  fromFolder: string;
  /** A folder's are those of the files inside. */
  tags: string[];
  /** Tags the target zone did not have before: the move made these names visible there. */
  newTags: string[];
}

export interface MoveResult {
  /** What could not go there and stayed where it was. */
  refused: number;
  /** Items that moved on their own. The ones inside a folder that moved are not listed. */
  items: MovedItem[];
  folders: MovedItem[];
}

/** What is asked to move, by id. */
export interface MoveSource {
  itemIds: string[];
  folderIds: string[];
}

/** Inside a zone a move is done at once and comes with its result; between zones it is a job. */
export type MoveStart = { id: null; result: MoveResult } | { id: string; zone: ZoneKind; result: null };

/** A tag that was renamed in another zone while this one was locked. */
export interface PendingTagRename {
  id: string;
  old: string;
  new: string;
  /** The zone that has the old name and could follow. */
  zone: ZoneRef;
}

/** How a renamed tag reaches a zone that was locked at the time. */
export type TagSyncMode = 'auto' | 'ask';

/** One line of the trash screen: an item or a folder that was deleted. */
export interface TrashEntry {
  id: string;
  kind: 'item' | 'folder';
  zone: ZoneKind;
  /** It has a password of its own: what it holds is not told, nor its name when it is hidden. */
  vault: boolean;
  /** File or folder name. */
  name: string;
  /** Folder names from the zone root to where it was, joined with a slash. Empty for the root. */
  path: string;
  /** Unix time in milliseconds. */
  deleted: number;
  size: number;
  modified: number;
  width: number;
  height: number;
  tags: string[];
  /** How many items a folder held. */
  items: number;
}

/** For each zone, whether what is deleted there skips the trash and is gone for good. */
export type DeletePolicy = Record<ZoneKind, boolean>;

/** What to do with the original files when importing. */
export type ImportMode = 'copy' | 'move';

export type JobKind = 'import' | 'delete' | 'export' | 'move' | 'protect' | 'unprotect';

/** How protected zones open and lock. All on by default. */
export interface ProtectedSettings {
  /** The master password may also open a single zone from its own prompt. */
  masterUnlocksSingle: boolean;
  /** They lock when the computer sleeps. */
  lockOnSleep: boolean;
  /** They lock when its screen does. */
  lockOnScreenLock: boolean;
}

/** What it takes to give a folder or a file a password of its own. */
export interface ProtectRequest {
  id: string;
  /** Its own. */
  password: string;
  /** The master password, which will open it too. */
  master: string;
  hideName: boolean;
  /** Only for a file. */
  hideTags: boolean;
  leaveOut: boolean;
}

/** What an import or a move would take, asked before starting it. */
export interface TransferCheck {
  /** Bytes it takes on the library's disk while it runs. */
  needed: number;
  /** Bytes the disk lacks for that; 0 when there is room. */
  missing: number;
  /** How many files cannot come, and the names of the first few. */
  blockedCount: number;
  blocked: string[];
}

/**
 * How a transfer cut by the app closing ended. `waiting`: it was going to a protected zone, and how it ends is known
 * once that zone is unlocked.
 */
export type CutTransfer = 'cancelled' | 'cancelledByLock' | 'completed' | 'waiting';

export type JobOrder = 'pause' | 'resume' | 'cancel';

/**
 * A long task the user started on purpose (import, delete, export, move between zones, protect a folder), running in the
 * background. It carries counts and ids only: the UI keeps the names.
 */
export interface Job {
  id: string;
  kind: JobKind;
  /** Destination folder of an import or a move; the folder that got or lost its password, by the id it has now. */
  folderId: string | null;
  total: number;
  done: number;
  /** The same in bytes, which moves also in the middle of a big file. Both are 0 when it is not known. */
  totalBytes: number;
  doneBytes: number;
  /** Not a supported image. */
  skipped: number;
  /** Could not be read, written or deleted. */
  failed: number;
  /** Originals of a move that could not be deleted, though their copies arrived. */
  kept: number;
  /** Error code of why it was called off, `cancelled` when the user did it. Nothing was changed, other than what `done` says. */
  problem: string | null;
  /** The file it was called off for. */
  blocked: string | null;
  finished: boolean;
  paused: boolean;
  /** Whether it can be paused or cancelled now: not once what it did is final. */
  stoppable: boolean;
}

export type ViewMode = 'masonry' | 'cards' | 'list' | 'headlines' | 'galaxy';

/** Subfolders before the items, after them, or not listed. */
/** `among`: the user placed folders by hand between the items (manual order). */
export interface FolderSlot {
  id: string;
  slot: number;
}

export type FolderPlacement = 'first' | 'last' | 'among' | 'none';

/**
 * A folder's own sort order, view mode and subfolder placement; a missing one is inherited. A
 * choice marked `below` also holds for the folders under it.
 */
export interface FolderView {
  folderId: string;
  sort?: SortKey | null;
  sortBelow?: boolean;
  mode?: ViewMode | null;
  modeBelow?: boolean;
  folders?: FolderPlacement | null;
  foldersBelow?: boolean;
  subitems?: 'on' | 'off' | null;
  subitemsBelow?: boolean;
}

/** Sets a folder's choice, or clears it (null) so the folder inherits again. */
export interface ViewChange {
  folderId: string;
  field: 'sort' | 'mode' | 'folders' | 'subitems';
  value: string | null;
  /** The choice also holds for the folders under this one. */
  below: boolean;
}

/** Error codes the service answers with; the UI translates them. */
export class ApiError extends Error {
  readonly code: string;

  constructor(code: string) {
    super(code);
    this.code = code;
  }
}

export interface LibraryApi {
  status(): Promise<LibraryStatus>;
  /** Switches to a library that already exists in a folder and returns its final path. */
  chooseLibrary(path: string): Promise<string>;
  /** First run: whether a folder can hold the library (empty, writable, with space). Changes nothing. */
  setupCheck(path: string): Promise<FolderCheck>;
  /** First run: creates the library in a folder, with its master password and the protected zones. */
  setupLibrary(request: SetupRequest): Promise<string>;
  /** Starts a backup. Resolves to false when the master password is wrong. `window` is the window's own settings. */
  createBackup(path: string, password: string, parts: BackupParts, window: string): Promise<boolean>;
  /** What a backup holds, or null when the password does not open it. */
  inspectBackup(path: string, password: string): Promise<BackupInfo | null>;
  /** Starts a restore. The folder is null when the backup has no library in it. False on a wrong password. */
  restoreBackup(path: string, password: string, target: RestoreTarget): Promise<boolean>;
  backupProgress(): Promise<BackupProgress | null>;
  cancelBackup(): Promise<void>;
  /** Forgets how the last one ended. */
  dismissBackup(): Promise<void>;
  /** Picks up folders and files added or removed outside the app. */
  scan(): Promise<void>;
  /** Thumbnail address, or null when the item has none (placeholder). */
  thumbUrl(item: Item): string | null;
  /** Address of the original file, or null when it cannot be shown. */
  fileUrl(item: Item): string | null;
  createFolder(parentId: string, name: string): Promise<string>;
  renameFolder(id: string, name: string): Promise<void>;
  /** Says how much room an import needs and which files cannot come. */
  checkImport(folderId: string, paths: string[], mode: ImportMode): Promise<TransferCheck>;
  /**
   * Starts importing files in the background; returns the job id. All of them arrive or none does, unless `leaveOut`
   * allows going on without the ones that cannot come.
   */
  startImport(folderId: string, paths: string[], mode: ImportMode, leaveOut: boolean): Promise<string>;
  /** How the transfers that were cut ended. Each one is told once. */
  takeCutTransfers(): Promise<CutTransfer[]>;
  /** Starts sending items and folders to the app trash; returns the job id. */
  startDelete(itemIds: string[], folderIds: string[]): Promise<string>;
  /** Starts writing readable copies of items to a folder outside the library; returns the job id. */
  startExport(itemIds: string[], path: string): Promise<string>;
  /** What a zone's trash holds, newest first. A protected zone's trash needs the zone open. */
  listTrash(zone: ZoneKind): Promise<TrashEntry[]>;
  /** Thumbnail address of a trashed item, or null when it has none. */
  trashThumbUrl(entry: TrashEntry): string | null;
  /** Brings an entry back where it was (making the folders again if they are gone). */
  restoreTrash(zone: ZoneKind, id: string): Promise<void>;
  /** Deletes one entry for good. */
  purgeTrash(zone: ZoneKind, id: string): Promise<void>;
  /** Deletes everything in a zone's trash for good; returns how many lines it had. */
  emptyTrash(zone: ZoneKind): Promise<number>;
  tagSync(): Promise<TagSyncMode>;
  setTagSync(mode: TagSyncMode): Promise<void>;
  /** Renames the open zones have not followed yet. */
  pendingTagRenames(): Promise<PendingTagRename[]>;
  /** Follows a rename (`join`) or keeps the tags apart; either way it is not asked again. */
  resolveTagRename(zone: ZoneRef, id: string, join: boolean): Promise<void>;
  deletePolicy(): Promise<DeletePolicy>;
  setDeletePolicy(zone: ZoneKind, on: boolean): Promise<void>;
  /** Shows a file or a folder of Public in the File Explorer. */
  reveal(id: string, folder: boolean): Promise<void>;
  /** Running jobs and the ones that finished in the last minute. */
  listJobs(): Promise<Job[]>;
  /** Pauses, resumes or cancels a job. Answers false when it was late for it. */
  orderJob(id: string, order: JobOrder): Promise<boolean>;
  /** Stored per-folder views (the root and Public folders only). */
  listViews(): Promise<FolderView[]>;
  /** Applies all the changes or none. Only for the root and Public folders. */
  setViews(changes: ViewChange[]): Promise<void>;
  checkMove(what: MoveSource, folderId: string): Promise<TransferCheck>;
  /** Moves items and folders. All that changes zone arrives or none does, unless `leaveOut` drops what cannot come. */
  startMove(what: MoveSource, folderId: string, leaveOut: boolean): Promise<MoveStart>;
  /** What a move that ran as a job did, once it ends. */
  moveResult(jobId: string): Promise<MoveResult>;
  /** Takes a move back: all returns to where it was and the tags it made visible are forgotten. Returns the job id. */
  undoMove(done: MoveResult): Promise<string>;
  /** What the player saw when it opened a video. Only for videos in Public. */
  setVideoMeta(id: string, meta: { width: number; height: number; duration: number }): Promise<void>;
  /** What the player learned about a song it opened: its length in milliseconds. */
  setAudioMeta(id: string, durationMs: number): Promise<void>;
  /** Replaces a video's thumbnail with a frame (an image file). The service draws it again before keeping it. */
  setThumbnail(id: string, frame: Blob): Promise<void>;
  /** Puts back the thumbnail that the last replacement took away. */
  restoreThumbnail(id: string): Promise<void>;
  /** The camera data and place of a photo, read when asked and never kept. Empty when it has none. */
  itemExif(id: string): Promise<ExifEntry[]>;
  /** The tags, properties, waveform and spectrogram of a song. */
  audioInfo(id: string): Promise<AudioInfo>;
  /** Whether the user follows this video or song (opens where it stopped), and where it was left. */
  resume(id: string): Promise<{ following: boolean; atMs: number }>;
  /** Starts or stops following it; `atMs` saves where it is now (only kept while it is followed). */
  setResume(id: string, following: boolean, atMs?: number): Promise<void>;
  /** The equalizer of a video or song as the player saved it, or null when it plays flat. */
  eq(id: string): Promise<unknown | null>;
  /** Saves the equalizer of a video or song, or clears it with null. */
  setEq(id: string, settings: unknown | null): Promise<void>;
  /** The marks of a video, earliest first. */
  listMarks(id: string): Promise<VideoMark[]>;
  addMark(id: string, atMs: number, name: string): Promise<VideoMark>;
  renameMark(id: string, markId: number, name: string): Promise<void>;
  deleteMark(id: string, markId: number): Promise<void>;
  /** Sets the title shown for an item; empty goes back to the file name. Returns the title now shown. */
  setItemTitle(id: string, title: string): Promise<string>;
  /** Puts items right before `before` (or last) in the folder's manual order. */
  reorderItems(folderId: string, ids: string[], before: string | null): Promise<void>;
  /** How many of the view's items come before each of its subfolders in the manual order. */
  folderSlots(viewId: string, deep: boolean): Promise<FolderSlot[]>;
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
  /** Every tag, most used first. Only tags of zones this session can read. */
  listAllTags(): Promise<TagInfo[]>;
  /** Makes a tag on purpose, with no files yet (or returns the one with that name). */
  createTag(name: string): Promise<TagInfo>;
  /** Gives the tags to the items, making the ones that do not exist yet. Returns how many items. */
  tagItems(ids: string[], tags: string[]): Promise<number>;
  /** Takes a tag off the items. Returns the tags left without files because of it. */
  untagItems(ids: string[], tag: string): Promise<string[]>;
  /** How many of the items carry each tag, for a bulk tag panel. Only items of zones this session can read are counted. */
  tagCounts(ids: string[]): Promise<TagCounts>;
  /** The items among `ids` that carry the tag (`has`) or lack it, so a bulk change can be undone exactly. */
  tagHolders(ids: string[], tag: string, has: boolean): Promise<string[]>;
  /** Renames a tag; onto an existing name the two become one. */
  renameTag(oldName: string, newName: string): Promise<TagInfo>;
  deleteTag(name: string): Promise<void>;
  /** Tags with no files that nobody chose to keep. */
  listOrphanTags(): Promise<string[]>;
  keepTag(name: string): Promise<void>;
  setTagColor(name: string, color: string | null): Promise<void>;
  /** Sends a tag to a zone (or takes it out of it). Only Public and open zones; a tag with files in a zone stays in it. */
  setTagZone(name: string, zone: ZoneKind, present: boolean): Promise<void>;
  /** Existing tags that look like a mistyped version of `name`. */
  similarTags(name: string): Promise<string[]>;
  unlockZone(zone: 'private', password: string): Promise<boolean>;
  /** Same work and same answer shape whether or not a hidden zone exists (INV-S6). */
  revealHidden(password: string): Promise<boolean>;
  /** Opens a folder or a file with a password of its own. */
  unlockVault(id: string, password: string): Promise<boolean>;
  lockVault(id: string): Promise<void>;
  /** What giving a folder or a file a password, or taking away the one it has, would need. */
  checkProtect(id: string): Promise<TransferCheck>;
  /** Gives a folder or a file a password of its own, in the background. The job id, or null when the master password is wrong. */
  protect(request: ProtectRequest): Promise<string | null>;
  /** Takes the password of an open folder or file away; returns the job id. */
  unprotect(id: string, leaveOut: boolean): Promise<string>;
  /** Chooses whether the name of an open folder or file with a password, and the tags of a file, are hidden while it is locked. */
  setHidden(id: string, what: { name?: boolean; tags?: boolean }): Promise<void>;
  /** `current` is its own password or the master one. True when it was right. */
  changeVaultPassword(id: string, current: string, next: string): Promise<boolean>;
  lockZone(zone: ZoneKind): Promise<void>;
  /** Changes the master password (GDD 5.3). Every zone keeps opening; true when the old one was right. */
  changeMasterPassword(oldPassword: string, newPassword: string): Promise<boolean>;
  /**
   * Gives a protected zone its own password (or, with null, takes it away so the master opens it).
   * `current` is the zone's own password or the master one. True when it was right.
   */
  changeZonePassword(zone: 'private' | 'hidden', current: string, next: string | null): Promise<boolean>;
  /** Opens every protected zone and folder at once. Fixed duration. */
  unlockWithMaster(password: string): Promise<boolean>;
  protectedSettings(): Promise<ProtectedSettings>;
  /** Saves the ones given and leaves the rest as they were. */
  setProtectedSettings(change: Partial<ProtectedSettings>): Promise<void>;
  lockAll(): Promise<void>;
  /** Somebody is using the app: the protected zones lock after `minutes` without this being called again; never, if 0. */
  reportActivity(minutes: number): Promise<void>;
}
