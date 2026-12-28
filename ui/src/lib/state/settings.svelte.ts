/** Appearance and behavior settings. They hold no library data, so localStorage is fine. */
import { SHOW_HIDDEN_ZONE_DEFAULT } from '../config';
import { COMMON_EXTENSIONS } from '../extensions';
import { parseHidden, withHidden } from '../file-types';

import { DEFAULT_THEME, isTheme, type Theme } from '../themes';

export type { Theme };
const STORAGE_KEY = 'laniakea.theme';
const ASK_DELETE_KEY = 'laniakea.askBeforeDelete';
const JOBS_POPUP_KEY = 'laniakea.showJobsPopup';
const HIDDEN_ZONE_KEY = 'laniakea.showHiddenZone';
const OPEN_ON_CLICK_KEY = 'laniakea.openOnClick';
const BACK_MODE_KEY = 'laniakea.backMode';

/** What the Back button does: the folder visited before, or the folder above. */
export type BackMode = 'history' | 'parent';
const ORPHAN_TAGS_KEY = 'laniakea.orphanTags';
const SUGGEST_TYPOS_KEY = 'laniakea.suggestTagTypos';
const WARN_DRAG_OUT_KEY = 'laniakea.warnOnDragOut';
const COVER_KEY = 'laniakea.coverInBackground';
const SHOW_ZONE_KEY = 'laniakea.showZoneBadge';
const AUTO_LOCK_KEY = 'laniakea.autoLockMinutes';
const FAVORITE_THEMES_KEY = 'laniakea.favoriteThemes';
const IMMERSIVE_ZOOM_KEY = 'laniakea.immersiveZoom';
const ADVANCED_AVAILABLE_KEY = 'laniakea.advancedAvailable';
const ADVANCED_ON_KEY = 'laniakea.advancedOn';
const IMMERSIVE_HIDE_KEY = 'laniakea.immersiveHideSeconds';
const GIF_THUMBS_KEY = 'laniakea.gifThumbs';
const EXT_ON_KEY = 'laniakea.extensionsOn';
const EXT_ALL_KEY = 'laniakea.extensionsAll';
const EXT_RARE_KEY = 'laniakea.extensionsRare';
const VIDEO_AUTOPLAY_KEY = 'laniakea.videoAutoplay';
const AUDIO_AUTOPLAY_KEY = 'laniakea.audioAutoplay';
const GIF_AUTOPLAY_KEY = 'laniakea.gifAutoplay';
const CRISP_BELOW_KEY = 'laniakea.crispBelow';
const AUDIO_VIEW_KEY = 'laniakea.audioView';
const AUDIO_NEXT_KEY = 'laniakea.audioNext';
const EQ_UNLIMITED_KEY = 'laniakea.eqUnlimited';
const ROOT_ORBIT_KEY = 'laniakea.rootOrbit';
const AUDIO_COVER_KEY = 'laniakea.audioCover';
const AUDIO_META_KEY = 'laniakea.audioMeta';
const HIDDEN_TYPES_KEY = 'laniakea.hiddenTypes';
const PAGING_KEY = 'laniakea.paging';

/** The views whose list can be cut into pages. */
export const PAGED_MODES = ['masonry', 'cards', 'list', 'headlines'] as const;
export type PagedMode = (typeof PAGED_MODES)[number];

/** Items per page offered in the list; 0 is no pages at all (scrolling on and on, the way it always worked). */
export const PAGE_PRESETS = [50, 100, 200, 500, 1000];
/** A page size typed by hand stays between these, so a page is never a handful of items nor too much to draw. */
export const PAGE_MIN = 20;
export const PAGE_MAX = 5000;

/** The saved page sizes. Anything that is not 0 or a whole number in range is dropped, so a stale or edited value cannot break the list. */
function storedPaging(): Record<PagedMode, number> {
  const sizes = Object.fromEntries(PAGED_MODES.map((m) => [m, 0])) as Record<PagedMode, number>;
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(PAGING_KEY) ?? 'null');
    if (saved && typeof saved === 'object') {
      for (const mode of PAGED_MODES) {
        const n = (saved as Record<string, unknown>)[mode];
        if (typeof n === 'number' && Number.isInteger(n) && n >= PAGE_MIN && n <= PAGE_MAX) sizes[mode] = n;
      }
    }
  } catch {
    // Unreadable: every view scrolls on and on.
  }
  return sizes;
}

/** The ways a song is drawn in the viewer, in the order the button cycles through them. */
export const AUDIO_VIEWS = ['wave', 'spectrum', 'live', 'liveWave', 'bands', 'realWave'] as const;
export type AudioView = (typeof AUDIO_VIEWS)[number];

/** Seconds without movement before the immersive full screen hides its controls. */
export const IMMERSIVE_HIDE_CHOICES = [1, 2, 3, 5, 10];
export const DEFAULT_IMMERSIVE_HIDE = 3;

/** Longest side, in pixels, up to which a picture is drawn with hard pixels by itself; 0 never does. */
export const CRISP_CHOICES = [0, 128, 200, 300, 512];
export const DEFAULT_CRISP_BELOW = 200;

/** The saved theme, or the default when nothing valid is saved. */
export function storedTheme(): Theme {
  const saved = localStorage.getItem(STORAGE_KEY);
  return isTheme(saved) ? saved : DEFAULT_THEME;
}

/** The favourite themes, in the order they were marked. Unknown ids (a removed theme) are dropped. */
function storedFavoriteThemes(): Theme[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(FAVORITE_THEMES_KEY) ?? '[]');
    return Array.isArray(saved) ? [...new Set(saved.filter(isTheme))] : [];
  } catch {
    return [];
  }
}

/** What to do with a tag whose last file went away. */
export type OrphanPolicy = 'ask' | 'keep' | 'delete';
export const ORPHAN_POLICIES: OrphanPolicy[] = ['ask', 'keep', 'delete'];

/** Reads an on/off setting that defaults to on. */
function readOn(key: string): boolean {
  return localStorage.getItem(key) !== 'off';
}

function writeOn(key: string, on: boolean): void {
  if (on) localStorage.removeItem(key);
  else localStorage.setItem(key, 'off');
}

/** The longest auto-lock time offered, in minutes. */
export const MAX_AUTO_LOCK = 240;

function readMinutes(key: string): number {
  const value = Number(localStorage.getItem(key));
  return Number.isFinite(value) && value > 0 ? Math.min(MAX_AUTO_LOCK, Math.round(value)) : 0;
}

/** Reads an on/off setting with the given default. */
function readFlag(key: string, fallback: boolean): boolean {
  const value = localStorage.getItem(key);
  return value === null ? fallback : value === 'on';
}

function readExtensions(): string[] {
  try {
    const raw = JSON.parse(localStorage.getItem(EXT_ON_KEY) ?? 'null') as unknown;
    if (Array.isArray(raw)) return raw.filter((x): x is string => typeof x === 'string' && (COMMON_EXTENSIONS as readonly string[]).includes(x));
  } catch {
    // A damaged value falls back to the default.
  }
  return ['gif'];
}

class Settings {
  theme = $state<Theme>(storedTheme());
  favoriteThemes = $state<Theme[]>(storedFavoriteThemes());
  /** Confirm before sending things to the trash. */
  askBeforeDelete = $state(readOn(ASK_DELETE_KEY));
  /** The pop-up that follows imports and deletes. The header icon always shows. */
  showJobsPopup = $state(readOn(JOBS_POPUP_KEY));
  /** List Hidden, locked, in the folder tree (relaxes INV-S6; see config.ts). */
  showHiddenZone = $state(readFlag(HIDDEN_ZONE_KEY, SHOW_HIDDEN_ZONE_DEFAULT));

  /** A plain click on a file opens its detail view; off, it only highlights it and a double click opens. */
  openOnClick = $state(readOn(OPEN_ON_CLICK_KEY));

  backMode = $state<BackMode>(localStorage.getItem(BACK_MODE_KEY) === 'parent' ? 'parent' : 'history');

  orphanPolicy = $state<OrphanPolicy>(
    ORPHAN_POLICIES.find((p) => p === localStorage.getItem(ORPHAN_TAGS_KEY)) ?? 'ask',
  );
  /** Suggest an existing tag when a new name looks like a typo of it. */
  suggestTagTypos = $state(readOn(SUGGEST_TYPOS_KEY));
  /** Whether a file of a protected zone carries a small lock badge. */
  showZoneBadge = $state(readOn(SHOW_ZONE_KEY));

  /** The common extensions that get a badge on thumbnails. GIF does by default: it is the one that may move. */
  extensionsOn = $state<string[]>(readExtensions());
  /** Every extension gets a badge (the specific switches do nothing then). */
  extensionsAll = $state(readFlag(EXT_ALL_KEY, false));
  /** The extensions without a switch of their own get a badge. */
  extensionsRare = $state(readFlag(EXT_RARE_KEY, false));

  setExtension(ext: string, on: boolean): void {
    const next = this.extensionsOn.filter((e) => e !== ext);
    if (on) next.push(ext);
    this.extensionsOn = next;
    localStorage.setItem(EXT_ON_KEY, JSON.stringify(next));
  }

  setExtensionsAll(on: boolean): void {
    this.extensionsAll = on;
    localStorage.setItem(EXT_ALL_KEY, on ? 'on' : 'off');
  }

  setExtensionsRare(on: boolean): void {
    this.extensionsRare = on;
    localStorage.setItem(EXT_RARE_KEY, on ? 'on' : 'off');
  }

  /** A video starts playing when it is opened in the viewer. Off: it opens paused. */
  videoAutoplay = $state(readFlag(VIDEO_AUTOPLAY_KEY, false));
  /** Kinds of file left out of every listing (see file-types.ts). Empty shows everything. Kept between sessions. */
  hiddenTypes = $state<string[]>(parseHidden(localStorage.getItem(HIDDEN_TYPES_KEY)));

  setTypeHidden(id: string, hide: boolean): void {
    this.hiddenTypes = withHidden(this.hiddenTypes, id, hide);
    localStorage.setItem(HIDDEN_TYPES_KEY, JSON.stringify(this.hiddenTypes));
  }

  showAllTypes(): void {
    this.hiddenTypes = [];
    localStorage.removeItem(HIDDEN_TYPES_KEY);
  }

  /** Show a song's cover beside the drawing. A song with no cover never shows the slot. */
  audioCover = $state(readFlag(AUDIO_COVER_KEY, true));

  setAudioCover(on: boolean): void {
    this.audioCover = on;
    localStorage.setItem(AUDIO_COVER_KEY, on ? 'on' : 'off');
  }

  /** Show the tags and the encoding of an audio in the side panel. Off: only the heading stays, with its button. */
  audioMeta = $state(readFlag(AUDIO_META_KEY, true));

  setAudioMeta(on: boolean): void {
    this.audioMeta = on;
    localStorage.setItem(AUDIO_META_KEY, on ? 'on' : 'off');
  }

  /** The root with only its folders shows them in orbit. Off: the three main folders are ordinary cards in the grid. */
  rootOrbit = $state(readFlag(ROOT_ORBIT_KEY, true));

  setRootOrbit(on: boolean): void {
    this.rootOrbit = on;
    localStorage.setItem(ROOT_ORBIT_KEY, on ? 'on' : 'off');
  }

  /** Let the equalizer boost past full scale, which can distort. Off: a limiter catches the peaks. */
  eqUnlimited = $state(readFlag(EQ_UNLIMITED_KEY, false));

  setEqUnlimited(on: boolean): void {
    this.eqUnlimited = on;
    localStorage.setItem(EQ_UNLIMITED_KEY, on ? 'on' : 'off');
  }

  /** When a song ends, the next one in the folder starts. Off: it stops. */
  audioNext = $state(readFlag(AUDIO_NEXT_KEY, false));

  setAudioNext(on: boolean): void {
    this.audioNext = on;
    localStorage.setItem(AUDIO_NEXT_KEY, on ? 'on' : 'off');
  }

  /** An animated GIF starts playing when opened (never with motion reduced). Off: it opens paused. */
  gifAutoplay = $state(readFlag(GIF_AUTOPLAY_KEY, true));

  /** Songs and other audio start playing when opened in the viewer; off, they open paused. */
  audioAutoplay = $state(readFlag(AUDIO_AUTOPLAY_KEY, false));

  setAudioAutoplay(on: boolean): void {
    this.audioAutoplay = on;
    localStorage.setItem(AUDIO_AUTOPLAY_KEY, on ? 'on' : 'off');
  }

  setVideoAutoplay(on: boolean): void {
    this.videoAutoplay = on;
    localStorage.setItem(VIDEO_AUTOPLAY_KEY, on ? 'on' : 'off');
  }

  setGifAutoplay(on: boolean): void {
    this.gifAutoplay = on;
    localStorage.setItem(GIF_AUTOPLAY_KEY, on ? 'on' : 'off');
  }

  /** GIF thumbnails move while they are in view. */
  gifThumbs = $state(readFlag(GIF_THUMBS_KEY, true));

  setGifThumbs(on: boolean): void {
    this.gifThumbs = on;
    localStorage.setItem(GIF_THUMBS_KEY, on ? 'on' : 'off');
  }

  /** How a song is drawn in the viewer; the one last chosen is kept. */
  audioView = $state<AudioView>(((v) => (AUDIO_VIEWS.includes(v as AudioView) ? (v as AudioView) : 'wave'))(localStorage.getItem(AUDIO_VIEW_KEY)));

  setAudioView(view: AudioView): void {
    this.audioView = view;
    localStorage.setItem(AUDIO_VIEW_KEY, view);
  }

  /** Items per page in each view; 0 scrolls on and on. */
  paging = $state<Record<PagedMode, number>>(storedPaging());

  /** The page size of a view, or 0 for one that is not paged (the galaxy). */
  pageSizeFor(mode: string): number {
    return (PAGED_MODES as readonly string[]).includes(mode) ? this.paging[mode as PagedMode] : 0;
  }

  setPageSize(mode: PagedMode, size: number): void {
    const n = size === 0 ? 0 : Math.min(PAGE_MAX, Math.max(PAGE_MIN, Math.round(size)));
    if (!Number.isFinite(n)) return;
    this.paging = { ...this.paging, [mode]: n };
    localStorage.setItem(PAGING_KEY, JSON.stringify(this.paging));
  }

  /** Pictures whose longest side is at most this are drawn with hard pixels (pixel art mode) without being asked. */
  crispBelow = $state(
    ((n) => (localStorage.getItem(CRISP_BELOW_KEY) !== null && CRISP_CHOICES.includes(n) ? n : DEFAULT_CRISP_BELOW))(Number(localStorage.getItem(CRISP_BELOW_KEY))),
  );

  setCrispBelow(pixels: number): void {
    if (!CRISP_CHOICES.includes(pixels)) return;
    this.crispBelow = pixels;
    localStorage.setItem(CRISP_BELOW_KEY, String(pixels));
  }

  /** Zoom and drag the video in immersive full screen. Off by default: nothing should move it by accident. */
  immersiveZoom = $state(readFlag(IMMERSIVE_ZOOM_KEY, false));

  /** Seconds still before the immersive full screen hides the controls and the pointer. */
  immersiveHideSeconds = $state(
    ((n) => (IMMERSIVE_HIDE_CHOICES.includes(n) ? n : DEFAULT_IMMERSIVE_HIDE))(Number(localStorage.getItem(IMMERSIVE_HIDE_KEY))),
  );

  setImmersiveHideSeconds(seconds: number): void {
    if (!IMMERSIVE_HIDE_CHOICES.includes(seconds)) return;
    this.immersiveHideSeconds = seconds;
    localStorage.setItem(IMMERSIVE_HIDE_KEY, String(seconds));
  }

  /** The advanced mode of the viewers (histogram, camera data) can be turned on. Off until the user allows it. */
  advancedAvailable = $state(readFlag(ADVANCED_AVAILABLE_KEY, false));
  /** Whether the user has it on. It stays as it is from one file to the next. */
  advancedOn = $state(readFlag(ADVANCED_ON_KEY, false));

  setAdvancedAvailable(on: boolean): void {
    this.advancedAvailable = on;
    localStorage.setItem(ADVANCED_AVAILABLE_KEY, on ? 'on' : 'off');
  }

  setAdvancedOn(on: boolean): void {
    this.advancedOn = on;
    localStorage.setItem(ADVANCED_ON_KEY, on ? 'on' : 'off');
  }

  setImmersiveZoom(on: boolean): void {
    this.immersiveZoom = on;
    localStorage.setItem(IMMERSIVE_ZOOM_KEY, on ? 'on' : 'off');
  }

  /** Minutes without activity before the protected zones lock by themselves; 0 is off. */
  autoLockMinutes = $state(readMinutes(AUTO_LOCK_KEY));

  setAutoLockMinutes(minutes: number): void {
    this.autoLockMinutes = Math.max(0, Math.min(MAX_AUTO_LOCK, Math.round(minutes)));
    if (this.autoLockMinutes === 0) localStorage.removeItem(AUTO_LOCK_KEY);
    else localStorage.setItem(AUTO_LOCK_KEY, String(this.autoLockMinutes));
  }

  setOrphanPolicy(policy: OrphanPolicy): void {
    this.orphanPolicy = policy;
    localStorage.setItem(ORPHAN_TAGS_KEY, policy);
  }

  setSuggestTagTypos(on: boolean): void {
    this.suggestTagTypos = on;
    writeOn(SUGGEST_TYPOS_KEY, on);
  }

  setShowZoneBadge(on: boolean): void {
    this.showZoneBadge = on;
    writeOn(SHOW_ZONE_KEY, on);
  }

  setBackMode(mode: BackMode): void {
    this.backMode = mode;
    localStorage.setItem(BACK_MODE_KEY, mode);
  }

  setOpenOnClick(on: boolean): void {
    this.openOnClick = on;
    writeOn(OPEN_ON_CLICK_KEY, on);
  }

  setTheme(theme: Theme): void {
    this.theme = theme;
    localStorage.setItem(STORAGE_KEY, theme);
  }

  /** Marks or unmarks a favourite. A new favourite goes last, so the order is the order they were marked. */
  toggleFavoriteTheme(theme: Theme): void {
    this.favoriteThemes = this.favoriteThemes.includes(theme)
      ? this.favoriteThemes.filter((id) => id !== theme)
      : [...this.favoriteThemes, theme];
    localStorage.setItem(FAVORITE_THEMES_KEY, JSON.stringify(this.favoriteThemes));
  }

  /** Whether dragging protected files out of the app warns that they will be readable there. */
  warnOnDragOut = $state(readOn(WARN_DRAG_OUT_KEY));

  setWarnOnDragOut(on: boolean): void {
    this.warnOnDragOut = on;
    writeOn(WARN_DRAG_OUT_KEY, on);
  }

  /** Hides the window's content while another one is in use and something protected is open. */
  coverInBackground = $state(readOn(COVER_KEY));

  setCoverInBackground(on: boolean): void {
    this.coverInBackground = on;
    writeOn(COVER_KEY, on);
  }

  setAskBeforeDelete(on: boolean): void {
    this.askBeforeDelete = on;
    writeOn(ASK_DELETE_KEY, on);
  }

  setShowJobsPopup(on: boolean): void {
    this.showJobsPopup = on;
    writeOn(JOBS_POPUP_KEY, on);
  }

  setShowHiddenZone(on: boolean): void {
    this.showHiddenZone = on;
    localStorage.setItem(HIDDEN_ZONE_KEY, on ? 'on' : 'off');
  }
}

export const settings = new Settings();
