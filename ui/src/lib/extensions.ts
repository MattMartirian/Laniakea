/**
 * The file extension shown as a small badge on thumbnails, and the choice of which extensions get one. Display only:
 * the extension is cut out of the file name, lower-cased and kept to letters and digits, so nothing odd in a name
 * can reach the page.
 */

/** The common extensions, each with its own switch in Settings. Other spellings of the same type map onto these. */
export const COMMON_EXTENSIONS = [
  'jpg', 'png', 'gif', 'webp', 'bmp', 'tiff', 'ico',
  'mp4', 'mkv', 'mov', 'avi', 'webm',
  'mp3', 'wav', 'flac', 'ogg', 'm4a', 'aac',
  'pdf', 'txt', 'md', 'docx',
] as const;

const ALIASES: Record<string, string> = { jpeg: 'jpg', jpe: 'jpg', jfif: 'jpg', tif: 'tiff', markdown: 'md', oga: 'ogg' };

/** What the badge says for a file name: its last extension, lower-case, or null when it has none or it is not plain. */
export function extensionOf(name: string): string | null {
  const dot = name.lastIndexOf('.');
  if (dot <= 0 || dot === name.length - 1) return null;
  const ext = name.slice(dot + 1).toLowerCase();
  if (!/^[a-z0-9]{1,8}$/.test(ext)) return null;
  return ALIASES[ext] ?? ext;
}

export interface ExtensionChoice {
  /** Every extension gets a badge, whatever the specific switches say. */
  all: boolean;
  /** Extensions without a switch of their own get one. */
  rare: boolean;
  /** The common extensions that have theirs on. */
  on: ReadonlySet<string>;
}

/** Whether a file with this name gets the badge, and with which text (without the dot). */
export function badgeFor(name: string, choice: ExtensionChoice): string | null {
  const ext = extensionOf(name);
  if (!ext) return null;
  if (choice.all) return ext;
  if ((COMMON_EXTENSIONS as readonly string[]).includes(ext)) return choice.on.has(ext) ? ext : null;
  return choice.rare ? ext : null;
}
