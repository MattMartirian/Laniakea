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

/** Image and video types the library can import today. */
const IMAGE_EXTENSIONS = ['jpg', 'jpeg', 'png', 'gif', 'webp', 'bmp', 'tif', 'tiff', 'mp4', 'm4v', 'mov', 'webm', 'ogv'];

/** Asks for image and video files. Resolves to an empty list when the user cancels. */
export async function pickImages(title: string, filterName: string): Promise<string[]> {
  const chosen = await open({
    multiple: true,
    title,
    filters: [{ name: filterName, extensions: IMAGE_EXTENSIONS }],
  });
  if (chosen === null) return [];
  return Array.isArray(chosen) ? chosen : [chosen];
}

export interface FileDropHandlers {
  /** Files are being dragged over the window. */
  hover: (dragging: boolean) => void;
  drop: (paths: string[]) => void;
}

/**
 * Follows files dragged onto the window from Explorer. Returns a function
 * that stops listening. Does nothing outside the desktop window.
 */
export async function onFileDrop(handlers: FileDropHandlers): Promise<() => void> {
  if (!hasNativeDialogs()) return () => {};
  const { getCurrentWebview } = await import('@tauri-apps/api/webview');
  return getCurrentWebview().onDragDropEvent(({ payload }) => {
    if (payload.type === 'enter') handlers.hover(payload.paths.length > 0);
    else if (payload.type === 'leave') handlers.hover(false);
    else if (payload.type === 'drop') {
      handlers.hover(false);
      if (payload.paths.length > 0) handlers.drop(payload.paths);
    }
  });
}

/**
 * Shows or hides the native title bar. Layouts that draw their own bar hide
 * it while they are on screen. Does nothing outside the desktop window.
 */
export async function setNativeFrame(visible: boolean): Promise<void> {
  if (!hasNativeDialogs()) return;
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  await getCurrentWindow().setDecorations(visible);
}

export type WindowCommand = 'minimize' | 'toggleMaximize' | 'close' | 'startDragging';

/** Minimizes, maximizes or restores, closes, or starts moving the window. */
export async function windowCommand(command: WindowCommand): Promise<void> {
  if (!hasNativeDialogs()) return;
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  await getCurrentWindow()[command]();
}

const DRAG_START_PX = 4;

/**
 * For a pointer-down on something that is also clickable: moves the window
 * once the pointer has travelled a few pixels, and leaves a plain click alone.
 */
export function startWindowDragOnMove(event: PointerEvent): void {
  if (event.button !== 0 || !hasNativeDialogs()) return;
  const target = event.currentTarget as HTMLElement;
  const { clientX, clientY, pointerId } = event;
  const stop = new AbortController();
  const { signal } = stop;
  target.setPointerCapture(pointerId);
  target.addEventListener(
    'pointermove',
    (e) => {
      if (Math.hypot(e.clientX - clientX, e.clientY - clientY) < DRAG_START_PX) return;
      stop.abort();
      void windowCommand('startDragging');
    },
    { signal },
  );
  target.addEventListener('pointerup', () => stop.abort(), { signal });
  target.addEventListener('pointercancel', () => stop.abort(), { signal });
}

/** Calls back with whether the window is maximized, now and on every resize. */
export async function onMaximizedChange(callback: (maximized: boolean) => void): Promise<() => void> {
  if (!hasNativeDialogs()) return () => {};
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  const win = getCurrentWindow();
  callback(await win.isMaximized());
  return win.onResized(async () => callback(await win.isMaximized()));
}
