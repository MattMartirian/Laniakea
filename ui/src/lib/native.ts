/**
 * Native dialogs of the desktop window (Tauri). In a plain browser they do
 * not exist, and the UI hides what needs them.
 */
import { open } from '@tauri-apps/plugin-dialog';

/** True inside the Laniakea desktop window. */
export function hasNativeDialogs(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

/** Asks for one folder. Resolves to null when the user cancels. */
export async function pickFolder(title: string, defaultPath?: string): Promise<string | null> {
  const chosen = await open({ directory: true, multiple: false, title, defaultPath });
  return typeof chosen === 'string' ? chosen : null;
}

/** Image types the library can import today. */
const IMAGE_EXTENSIONS = ['jpg', 'jpeg', 'png', 'gif', 'webp', 'bmp', 'tif', 'tiff'];

/** Asks for image files. Resolves to an empty list when the user cancels. */
export async function pickImages(title: string, filterName: string): Promise<string[]> {
  const chosen = await open({
    multiple: true,
    title,
    filters: [{ name: filterName, extensions: IMAGE_EXTENSIONS }],
  });
  if (chosen === null) return [];
  return Array.isArray(chosen) ? chosen : [chosen];
}
