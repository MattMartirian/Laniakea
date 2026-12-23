/**
 * The marks of the video open in the viewer: moments the user flagged, each with a name of their own. They are
 * kept by the service with the video; this keeps a copy for the timeline and the list, in time order.
 */
import { api } from '../api';
import type { VideoMark } from '../api/types';

export class VideoMarks {
  list = $state<VideoMark[]>([]);
  private id: string | null = null;

  /** Loads the marks of a video, or clears them for `null` (an image, or nothing open). */
  async load(id: string | null): Promise<void> {
    this.id = id;
    this.list = [];
    if (!id) return;
    try {
      const marks = await api.listMarks(id);
      // The viewer may have moved to another item while this was on its way.
      if (this.id === id) this.list = marks;
    } catch {
      // A video the service has no marks for just shows none.
    }
  }

  /** Flags `seconds` of the video. Resolves to the mark, or undefined when it could not be kept. */
  async add(seconds: number, name = ''): Promise<VideoMark | undefined> {
    const id = this.id;
    if (!id) return undefined;
    const mark = await api.addMark(id, seconds * 1000, name);
    if (this.id !== id) return mark;
    this.list = [...this.list, mark].sort((a, b) => a.atMs - b.atMs || a.id - b.id);
    return mark;
  }

  async rename(mark: VideoMark, name: string): Promise<void> {
    const id = this.id;
    if (!id) return;
    await api.renameMark(id, mark.id, name);
    if (this.id === id) this.list = this.list.map((m) => (m.id === mark.id ? { ...m, name: name.trim() } : m));
  }

  async remove(mark: VideoMark): Promise<void> {
    const id = this.id;
    if (!id) return;
    await api.deleteMark(id, mark.id);
    if (this.id === id) this.list = this.list.filter((m) => m.id !== mark.id);
  }
}
