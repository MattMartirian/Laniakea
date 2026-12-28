/**
 * Native dialogs of the desktop window (Tauri). In a plain browser they do
 * not exist, and the UI hides what needs them.
 */
import { open, save } from '@tauri-apps/plugin-dialog';

/** True inside the Laniakea desktop window. */
export function hasNativeDialogs(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

/** Asks for one folder. Resolves to null when the user cancels. */
export async function pickFolder(title: string, defaultPath?: string): Promise<string | null> {
  const chosen = await open({ directory: true, multiple: false, title, defaultPath });
  return typeof chosen === 'string' ? chosen : null;
}

const BACKUP_FILTER = { name: 'Laniakea', extensions: ['lkbackup'] };

/** Asks where to write a backup; the system warns before one is replaced. Resolves to null when the user cancels. */
export function pickBackupTarget(title: string, name: string): Promise<string | null> {
  return save({ title, defaultPath: name, filters: [BACKUP_FILTER] });
}

/** Asks for an existing backup. Resolves to null when the user cancels. */
export async function pickBackup(title: string): Promise<string | null> {
  const chosen = await open({ multiple: false, title, filters: [BACKUP_FILTER] });
  return typeof chosen === 'string' ? chosen : null;
}

/** Asks for files of any kind. Resolves to an empty list when the user cancels. */
export async function pickFiles(title: string): Promise<string[]> {
  const chosen = await open({ multiple: true, title });
  if (chosen === null) return [];
  return Array.isArray(chosen) ? chosen : [chosen];
}

/** Asks for one or more folders. Resolves to an empty list when the user cancels. */
export async function pickFolders(title: string): Promise<string[]> {
  const chosen = await open({ directory: true, multiple: true, title });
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

/** The Laniakea mark drawn in a theme's colours (the same drawing as `icons/make_icons.py` and the logo), as PNG bytes. */
async function markIcon(background: string, accent: string): Promise<Uint8Array> {
  const size = 256;
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = size;
  const g = canvas.getContext('2d');
  if (!g) throw new Error('no_canvas');
  g.scale(size / 32, size / 32);
  g.fillStyle = background;
  g.beginPath();
  g.roundRect(0, 0, 32, 32, 7);
  g.fill();
  // The mark sits a little inside the tile so it breathes.
  g.translate(16, 16);
  g.scale(0.8, 0.8);
  g.translate(-16, -16);
  g.strokeStyle = accent;
  g.fillStyle = accent;
  g.lineWidth = 2.4;
  g.lineCap = 'round';
  g.stroke(new Path2D('M16 4c7 0 12 5 12 12M16 28C9 28 4 23 4 16M8 9c3-3 9-3 12 1M24 23c-3 3-9 3-12-1'));
  g.beginPath();
  g.arc(16, 16, 3.4, 0, Math.PI * 2);
  g.fill();
  const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done, 'image/png'));
  if (!blob) throw new Error('no_png');
  return new Uint8Array(await blob.arrayBuffer());
}

/**
 * Gives the window (title bar and taskbar) the app's icon in the colours of the theme on screen. The file's own icon
 * in Explorer stays the default one: Windows reads that from the program. Does nothing outside the desktop window.
 */
export async function setWindowIcon(background: string, accent: string): Promise<void> {
  if (!hasNativeDialogs()) return;
  try {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    await getCurrentWindow().setIcon(await markIcon(background, accent));
  } catch {
    // The icon is a nicety: a window that cannot change it keeps the one it has.
  }
}
