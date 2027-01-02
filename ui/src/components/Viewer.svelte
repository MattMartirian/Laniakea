<script lang="ts">
  /**
   * Immersive viewer over the whole screen. Steps through the items of the
   * current list with the arrow keys; Escape closes and focus goes back to
   * where it was. The preview keeps the item's real aspect ratio.
   */
  import { onDestroy, onMount, untrack } from 'svelte';
  import Icon from './Icon.svelte';
  import FileView from './FileView.svelte';
  import UnlockPanel from './UnlockPanel.svelte';
  import ImageView, { stepZoom } from './ImageView.svelte';
  import AudioView from './AudioView.svelte';
  import ItemDetails from './ItemDetails.svelte';
  import AudioTags from './AudioTags.svelte';
  import { Resume } from '../lib/state/resume.svelte';
  import { Equalizer } from '../lib/state/eq.svelte';
  import { existingGraph, graphOf, releaseGraph } from '../lib/audio-graph';
  import { filtersFor, isFlat } from '../lib/eq';
  import EqPanel from './EqPanel.svelte';
  import { startPoint } from '../lib/resume-point';
  import VideoBar from './VideoBar.svelte';
  import MarkList from './MarkList.svelte';
  import AdvancedInfo from './AdvancedInfo.svelte';
  import ComparePicker from './ComparePicker.svelte';
  import ErrorText from './ErrorText.svelte';
  import type { Playable } from '../lib/playable';
  import MenuButton, { type MenuGroup } from './MenuButton.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { api } from '../lib/api';
  import { errorText, itemLabel } from '../lib/library-actions';
  import { library } from '../lib/state/library.svelte';
  import { AUDIO_VIEWS, settings } from '../lib/state/settings.svelte';
  import { hint, shortcuts } from '../lib/state/shortcuts.svelte';
  import { listing } from '../lib/state/listing.svelte';
  import { toasts } from '../lib/state/toasts.svelte';
  import { formatDuration } from '../lib/format';
  import { bumpThumb } from '../lib/state/thumbversion.svelte';
  import { captureFrame } from '../lib/player';
  import { VideoControls } from '../lib/video-controls.svelte';
  import { VideoMarks } from '../lib/state/video-marks.svelte';
  import { mCollapse, mError, mFade, mSidePanel } from '../lib/motion/transitions';
  import { motion } from '../lib/motion/index.svelte';
  import type { AudioInfo, Item, VideoMark } from '../lib/api/types';

  let { index = $bindable(), onClose }: { index: number; onClose: () => void } = $props();

  let dialog = $state<HTMLDivElement>();
  let showInfo = $state(true);
  let returnTo: Element | null = null;
  let imageView = $state<ImageView>();
  /** The image the main one is compared with, a visitor: the title, details, tags and arrows stay the main image's. */
  let visitor = $state<Item | null>(null);
  let picking = $state(false);
  let video = $state<Playable>();
  let mediaFailed = $state(false);
  let zoom = $state(1);
  /** The size the picture is drawn at, as a share of its real pixels. */
  let shownScale = $state(1);
  let rotation = $state(0);
  /** Pixel art mode: no smoothing when enlarged (GDD 7.2). Kept while browsing. */
  /** Hard pixels: null lets the size of the picture decide (see Settings); true or false is the user's choice. */
  let pixelArt = $state<boolean | null>(null);
  let crispShown = $state(false);

  const source = $derived(listing.source);
  const count = $derived(source?.count ?? 0);
  const fresh = $derived(source?.at(index));
  // The file the user chose by looking at it stays on screen until they move to another one. A refresh (a tag
  // was added, say) empties the list for a moment, and one that drops the file from the list (the tag it was
  // filtered by was just taken off) puts another file at this place. Neither may tear the image down, swap it or
  // make it zoom and snap back.
  let chosen = $state<{ index: number; item: Item } | null>(null);
  $effect(() => {
    if (fresh && chosen?.index !== index) chosen = { index, item: fresh };
  });
  /** The list now has another file where the open one was: it no longer matches, but it stays open. */
  const pinned = $derived(!!fresh && chosen?.index === index && chosen.item.id !== fresh.id);
  const item = $derived(pinned ? chosen?.item : (fresh ?? (chosen?.index === index ? chosen.item : undefined)));
  /** What effects follow: a refresh gives the same file as a new object, and an effect on the object would start over. */
  const itemId = $derived(item?.id);

  // The pictures on either side are fetched and decoded ahead, so stepping to one shows it at once instead of its
  // thumbnail first. Only still pictures (a GIF or a video plays through its own player), and only the next two
  // each way, held here until the viewer moves on so they are not dropped before they are needed.
  let ahead: HTMLImageElement[] = [];
  $effect(() => {
    const at = index;
    void count;
    const next = [-1, 1, 2, -2].flatMap((step) => {
      const other = untrack(() => source?.at(at + step));
      if (!other || other.kind !== 'image' || other.missing || /\.gif$/i.test(other.name)) return [];
      const url = api.fileUrl(other);
      return url ? [url] : [];
    });
    ahead = next.map((url) => {
      const image = new Image();
      image.decoding = 'async';
      image.src = url;
      void image.decode().catch(() => undefined);
      return image;
    });
    return () => {
      ahead = [];
    };
  });

  // The title can be edited in the panel; the list catches up after a refresh.
  let edited = $state<{ id: string; title: string } | null>(null);
  let editing = $state(false);
  let draft = $state('');
  let titleError = $state('');
  const shownTitle = $derived(item && edited?.id === item.id ? edited.title : (item ? itemLabel(item) : ''));

  function startEdit(): void {
    draft = shownTitle;
    titleError = '';
    editing = true;
  }

  async function saveTitle(): Promise<void> {
    if (!item) return;
    try {
      const title = await api.setItemTitle(item.id, draft);
      edited = { id: item.id, title };
      editing = false;
      void library.refresh();
    } catch (err) {
      titleError = errorText(err);
    }
  }

  function onTitleKey(event: KeyboardEvent): void {
    // The viewer's own keys (arrows, Escape) must not fire while typing.
    event.stopPropagation();
    if (event.key === 'Enter') {
      event.preventDefault();
      void saveTitle();
    } else if (event.key === 'Escape') {
      editing = false;
    }
  }

  // Leaving the item drops an unfinished edit.
  $effect(() => {
    void itemId;
    editing = false;
  });

  // Make sure the shown item and its neighbors are loaded.
  $effect(() => {
    if (!source) return;
    for (const i of [index - 1, index, index + 1]) {
      if (i >= 0 && i < count && !source.at(i)) source.load(i);
    }
  });

  onMount(() => {
    returnTo = document.activeElement;
    // The dialog itself holds the focus, not a button: Space must play or pause, not press "close". A locked file that was
    // opened asks for its password at once; one that is only stepped over leaves the arrow keys working.
    ((item?.locked && dialog?.querySelector<HTMLElement>('input[type="password"]')) || dialog)?.focus();
    // The wheel belongs to the viewer: only the details panel scrolls (the image uses it to zoom), so nothing
    // reaches the list behind. A listener set here, because Svelte's own wheel handlers are passive.
    const keepWheel = (event: WheelEvent) => {
      if (!(event.target instanceof Element) || !event.target.closest('.info')) event.preventDefault();
    };
    dialog?.addEventListener('wheel', keepWheel, { passive: false });
    const onFullscreen = () => (fullscreen = document.fullscreenElement === dialog);
    document.addEventListener('fullscreenchange', onFullscreen);
    return () => {
      dialog?.removeEventListener('wheel', keepWheel);
      document.removeEventListener('fullscreenchange', onFullscreen);
    };
  });

  // Give focus back unless something else already took it.
  onDestroy(() => {
    const now = document.activeElement;
    const stale = now === document.body || (dialog?.contains(now) ?? false);
    if (stale && returnTo instanceof HTMLElement) returnTo.focus();
  });

  function go(delta: number): void {
    // The next file slid into the open one's place when it dropped out of the list, so forward is where it is.
    const from = pinned && delta > 0 ? delta - 1 : delta;
    const next = Math.max(0, Math.min(count - 1, index + from));
    // Same place, other file: the one that slid in becomes the open one.
    if (next === index && fresh) chosen = { index, item: fresh };
    index = next;
  }

  /** The locked file on screen has opened. What it is places it elsewhere in the list, so it is followed there. */
  async function unlocked(file: Item): Promise<void> {
    dialog?.focus();
    const at = (await source?.find(file.id)) ?? -1;
    if (item?.id !== file.id) return;
    if (at < 0) return onClose();
    chosen = { index: at, item: file };
    index = at;
  }

  // Every item starts fitted and upright.
  $effect(() => {
    void itemId;
    zoom = 1;
    rotation = 0;
  });

  const isVideo = $derived(item?.kind === 'video');
  const isAudio = $derived(item?.kind === 'audio');
  /** A kind the app does not open: nothing to zoom, turn or compare. */
  const isFile = $derived(item?.kind === 'file');
  /** Has a timeline the bar drives, marks and a section: a video or a song. */
  const isTimed = $derived(isVideo || isAudio);
  /** What the media worker read from the song on screen; null while it is read, and for anything but a song. */
  let audioInfo = $state<AudioInfo | null>(null);
  // Followed by the song's id, so a tag edit (a new item object for the same file) does not read it again.
  const songId = $derived(isAudio ? itemId : undefined);
  $effect(() => {
    const id = songId;
    audioInfo = null;
    if (!id) return;
    let alive = true;
    api.audioInfo(id).then(
      (info) => alive && (audioInfo = info),
      () => undefined,
    );
    return () => {
      alive = false;
    };
  });
  // Turning hard pixels off is for the picture at hand; the next one is decided by its size again.
  $effect(() => {
    void itemId;
    untrack(() => {
      if (pixelArt === false) pixelArt = null;
    });
  });
  /**
   * Something the bar and the video keys drive: a video, or a GIF with more than one frame. A `bind:this` that
   * lost its element (the song or video just left) leaves `null` in `video`, which is no player: counting it as one
   * was what kept the bar of the last item on screen over a picture.
   */
  const isMedia = $derived(isTimed || (video != null && !(video instanceof HTMLVideoElement || video instanceof HTMLAudioElement)));
  // A GIF's player goes away with its item: do not keep it as the player of the next one.
  $effect(() => {
    void itemId;
    const timed = isTimed;
    untrack(() => {
      if (video == null) {
        video = undefined;
        return;
      }
      // The element of the video that was on screen is of no use to a picture: letting it stay kept the time
      // control (and the keys that drive it) attached to a video nobody is looking at.
      if (!(video instanceof HTMLMediaElement) || !timed || !video.isConnected) video = undefined;
    });
  });

  // The volume the user left is kept from one video to the next.
  const controls = new VideoControls();
  // Following a video must depend on the video alone: `attach` reads the controls' own state (speed, volume), and
  // an effect that tracked it would start over, clearing the section, every time one of them changed.
  $effect(() => {
    const player = video;
    if (!player) return undefined;
    return untrack(() => {
      const detach = controls.attach(player);
      // Opens playing or paused as Settings say, one choice each for videos, songs and GIFs (which also wait with motion reduced).
      const handedOver = playNext && isAudio;
      playNext = false;
      const start = handedOver || (player instanceof HTMLMediaElement ? (isAudio ? settings.audioAutoplay : settings.videoAutoplay) : settings.gifAutoplay && motion.level === 'full');
      if (start) controls.togglePlay();
      return detach;
    });
  });

  function toggleFullscreen(): void {
    if (document.fullscreenElement) void document.exitFullscreen();
    else void dialog?.requestFullscreen().catch(() => undefined);
  }

  const fullscreenGroups = $derived<MenuGroup[]>([
    {
      items: [
        { id: 'window', icon: 'expand', label: t('viewer.fullscreen.window'), checked: !controls.immersive, onselect: () => setFullscreenMode(false) },
        { id: 'immersive', icon: 'eye', label: hint(t('viewer.fullscreen.immersive'), 'immersive'), checked: controls.immersive, onselect: () => setFullscreenMode(true) },
      ],
    },
  ]);

  /** Chooses the kind of full screen, remembers it, and goes to full screen (or changes it if already there). */
  function setFullscreenMode(immersive: boolean): void {
    // Choosing the immersive kind while already in it puts the picture back at 100%, in the middle.
    if (immersive && fullscreen && controls.immersive) {
      imageView?.zoomTo(1);
      imageView?.center();
      return;
    }
    controls.setImmersive(immersive);
    if (!document.fullscreenElement) void dialog?.requestFullscreen().catch(() => undefined);
  }

  // Immersive full screen: the video fills the screen and the controls, the bar and the pointer hide when
  // nothing has moved for a few seconds; any movement or key brings them back.
  let fullscreen = $state(false);
  const immersive = $derived(fullscreen && controls.immersive);
  let idle = $state(false);
  let idleTimer: ReturnType<typeof setTimeout> | undefined;
  let pointerAt = { x: -1, y: -1 };

  function wake(): void {
    idle = false;
    clearTimeout(idleTimer);
    if (immersive) idleTimer = setTimeout(() => (idle = true), settings.immersiveHideSeconds * 1000);
  }

  function onPointerActivity(event: PointerEvent): void {
    // Hiding the pointer can make the browser report a move with no distance: that is not the user.
    if (event.type === 'pointermove' && Math.hypot(event.clientX - pointerAt.x, event.clientY - pointerAt.y) < 3) return;
    pointerAt = { x: event.clientX, y: event.clientY };
    wake();
  }

  // Entering immersive with zoom off leaves the video fitted: whatever zoom it had before is dropped.
  $effect(() => {
    if (immersive && isMedia && !settings.immersiveZoom) {
      imageView?.zoomTo(1);
      imageView?.center();
    }
  });

  $effect(() => {
    if (immersive) wake();
    else {
      clearTimeout(idleTimer);
      idle = false;
    }
    return () => clearTimeout(idleTimer);
  });

  /** The frame on screen becomes the video's thumbnail, and the message offers to take that back. */
  // Following a file: the user marked this video or song to open where it stopped.
  const resume = new Resume();
  $effect(() => {
    void resume.load(isTimed && itemId ? itemId : null);
  });
  /** The item the saved point was already applied to, so it is applied once per opening. */
  let resumed = '';
  // Leaving the item forgets it, so coming back to it (another file in between, then this one again) resumes it again.
  $effect(() => {
    const id = itemId;
    return () => {
      if (resumed === id) resumed = '';
    };
  });
  $effect(() => {
    const player = video;
    const id = itemId;
    if (!isTimed || !id || !resume.ready || !resume.following || !(player instanceof HTMLMediaElement) || resumed === id) return;
    resumed = id;
    const apply = () => {
      const at = startPoint(resume.startAt, player.duration);
      if (at > 0) player.currentTime = at;
    };
    if (player.readyState >= 1) apply();
    else player.addEventListener('loadedmetadata', apply, { once: true });
  });
  $effect(() => {
    if (isTimed && resume.following) resume.save(controls.time);
  });
  // Pausing, or leaving, saves the exact place.
  $effect(() => {
    const player = video;
    if (!(player instanceof HTMLMediaElement)) return undefined;
    const keep = () => resume.save(player.currentTime, true);
    player.addEventListener('pause', keep);
    return () => {
      player.removeEventListener('pause', keep);
      keep();
    };
  });
  // The equalizer of this video or song. It sits in the audio path only once a band is not flat, so a file nobody
  // equalized plays exactly as before. Video gets it only in the advanced mode, audio always.
  const equalizer = new Equalizer();
  const eqAvailable = $derived(isAudio || (isVideo && settings.advancedAvailable && settings.advancedOn));
  $effect(() => {
    void equalizer.load(isTimed && itemId ? itemId : null);
    return () => equalizer.flush();
  });
  // The audio graph belongs to the element on screen: when it goes, so does the context behind it.
  $effect(() => {
    const player = video;
    if (!(player instanceof HTMLMediaElement)) return undefined;
    return () => releaseGraph(player);
  });
  $effect(() => {
    const player = video;
    if (!equalizer.ready || !(player instanceof HTMLMediaElement)) return;
    const specs = filtersFor(equalizer.eq);
    const graph = existingGraph(player) ?? (isFlat(specs) ? undefined : graphOf(player));
    graph?.setFilters(specs);
    graph?.limit(!settings.eqUnlimited);
  });
  $effect(() => {
    if (!eqAvailable) equalizer.open = false;
  });
  async function toggleFollow(): Promise<void> {
    try {
      await resume.set(!resume.following, controls.time);
      toasts.show(t(resume.following ? 'viewer.follow.enabled' : 'viewer.follow.disabled'));
    } catch {
      toasts.show(t('viewer.follow.failed'));
    }
  }

  // A song that ends can hand over to the next one in the folder, if Settings say so.
  let playNext = false;
  $effect(() => {
    const player = video;
    if (!isAudio || !(player instanceof HTMLMediaElement)) return undefined;
    const advance = () => {
      if (!settings.audioNext || index >= count - 1) return;
      playNext = true;
      go(1);
    };
    player.addEventListener('ended', advance);
    return () => player.removeEventListener('ended', advance);
  });

  // Marks: moments flagged in the video, kept with it.
  const marks = new VideoMarks();
  $effect(() => {
    void marks.load(isTimed && itemId ? itemId : null);
  });

  async function addMark(): Promise<void> {
    if (!isTimed) return;
    try {
      await marks.add(controls.time);
      toasts.show(t('viewer.mark.added', { time: formatDuration(controls.time * 1000) }));
    } catch {
      toasts.show(t('viewer.mark.failed'));
    }
  }

  function jumpToMark(mark: VideoMark): void {
    controls.seek(mark.atMs / 1000);
  }

  async function renameMark(mark: VideoMark, name: string): Promise<void> {
    try {
      await marks.rename(mark, name);
    } catch {
      toasts.show(t('viewer.mark.failed'));
    }
  }

  async function removeMark(mark: VideoMark): Promise<void> {
    try {
      await marks.remove(mark);
    } catch {
      toasts.show(t('viewer.mark.failed'));
      return;
    }
    toasts.show(t('viewer.mark.deleted'), {
      label: t('viewer.mark.undo'),
      run: async () => {
        try {
          await marks.add(mark.atMs / 1000, mark.name);
        } catch {
          toasts.show(t('viewer.mark.failed'));
        }
      },
    });
  }

  async function useFrame(): Promise<void> {
    if (!item || !(video instanceof HTMLVideoElement)) return;
    const id = item.id;
    try {
      await api.setThumbnail(id, await captureFrame(video));
      bumpThumb(id);
    } catch {
      toasts.show(t('viewer.frameThumb.failed'));
      return;
    }
    toasts.show(t('viewer.frameThumb.done'), {
      label: t('viewer.frameThumb.undo'),
      run: async () => {
        try {
          await api.restoreThumbnail(id);
          bumpThumb(id);
          toasts.show(t('viewer.frameThumb.undone'));
        } catch (err) {
          toasts.show(errorText(err));
        }
      },
    });
  }

  /** Starts a comparison (asking for the image), or ends the one that is on. */
  function toggleCompare(): void {
    if (visitor) visitor = null;
    else picking = true;
  }

  function zoomBy(up: boolean): void {
    if (immersive && isMedia && !settings.immersiveZoom) return;
    imageView?.zoomStep(up);
  }

  /** Keeps Tab inside the viewer while it is open (modal dialog). */
  function trapTab(event: KeyboardEvent): void {
    const focusable = [...(dialog?.querySelectorAll<HTMLElement>('button') ?? [])];
    if (focusable.length === 0) return;
    const first = focusable[0];
    const last = focusable[focusable.length - 1];
    if (event.shiftKey && document.activeElement === first) {
      last.focus();
      event.preventDefault();
    } else if (!event.shiftKey && document.activeElement === last) {
      first.focus();
      event.preventDefault();
    }
  }

  function onKeydown(event: KeyboardEvent): void {
    wake();
    // Typing in a field (a tag, a title) is not a shortcut: R must write an r, not rotate the image.
    const target = event.target;
    const slider = target instanceof HTMLInputElement && target.type === 'range';
    const typing = target instanceof HTMLElement && !slider && (target.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName));
    if (typing && event.key !== 'Escape') return;
    if (event.key === 'Escape') {
      onClose();
      event.preventDefault();
      event.stopPropagation();
      return;
    }
    if (event.key === 'Tab') return trapTab(event);
    // Space alone plays or pauses a video or an audio, unless the focus is on something Space already works on
    // (a button, a menu entry, a switch...): that one gets it, so nothing is toggled twice.
    if (event.key === ' ' && !event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey && isMedia) {
      const own = target instanceof HTMLElement && target.closest('button, a[href], summary, select, [role="menuitem"], [role="menuitemradio"], [role="menuitemcheckbox"], [role="option"], [role="radio"], [role="tab"], [role="switch"], [role="combobox"], input:not([type="range"])');
      if (!own) {
        controls.togglePlay();
        event.preventDefault();
        event.stopPropagation();
        return;
      }
    }
    // A slider (the timeline, the volume) that has the focus keeps its own bare keys; a combination still works.
    if (slider && !event.ctrlKey && !event.altKey && !event.metaKey) return;
    // The arrows alone step through the files, unless what has the focus moves with them (a menu, the divider...).
    const step = event.key === 'ArrowLeft' ? -1 : event.key === 'ArrowRight' ? 1 : 0;
    if (step !== 0 && !event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey) {
      const own = target instanceof Element && target.closest('[role="menu"], [role="listbox"], [role="combobox"], [role="slider"], [role="separator"], [role="radiogroup"], [role="tablist"]');
      if (own || picking || event.defaultPrevented) return;
      go(step);
      event.preventDefault();
      event.stopPropagation();
      return;
    }
    const id = shortcuts.match(event);
    if (id === null || !runShortcut(id)) return;
    event.preventDefault();
    event.stopPropagation();
  }

  /** Does what a shortcut says. False when it does not apply to what is open (a video shortcut on an image). */
  function runShortcut(id: string): boolean {
    switch (id) {
      case 'prevFile': go(-1); return true;
      case 'nextFile': go(1); return true;
      case 'info': showInfo = !showInfo; return true;
      case 'compare':
        if (isTimed || isFile) return false;
        toggleCompare();
        return true;
      case 'advanced':
        if (!settings.advancedAvailable) return false;
        settings.setAdvancedOn(!settings.advancedOn);
        showInfo = true;
        return true;
      case 'zoomIn': zoomBy(true); return true;
      case 'zoomOut': zoomBy(false); return true;
      case 'zoomFit': imageView?.zoomTo(1); return true;
      case 'rotate': rotation += 90; return true;
      case 'pixelArt': pixelArt = !crispShown; return true;
      case 'fullscreen': toggleFullscreen(); return true;
      case 'immersive': setFullscreenMode(true); return true;
    }
    if (!isMedia) return false;
    switch (id) {
      case 'playPause': controls.togglePlay(); return true;
      case 'skipBack': controls.skipBy(-controls.skip); return true;
      case 'skipForward': controls.skipBy(controls.skip); return true;
      case 'framePrev': if (isAudio) return false; controls.step(-1); return true;
      case 'frameNext': if (isAudio) return false; controls.step(1); return true;
      case 'speedDown': controls.nudgeRate(-1); return true;
      case 'speedUp': controls.nudgeRate(1); return true;
      case 'speedReset': controls.setRate(1); return true;
      case 'reverse': if (isAudio) return false; controls.setReverse(!controls.reverse); return true;
      case 'section': controls.touchSection(); return true;
      case 'mark': void addMark(); return true;
      case 'volumeUp': controls.nudgeLevel(0.05); return true;
      case 'volumeDown': controls.nudgeLevel(-0.05); return true;
      case 'mute': controls.toggleMute(); return true;
      case 'goto': controls.jumping = true; return true;
    }
    return false;
  }
</script>

<div
  bind:this={dialog}
  class={['viewer', { immersive, idle: immersive && idle }]}
  role="dialog"
  aria-modal="true"
  aria-label={t('viewer.label')}
  tabindex="-1"
  onkeydown={onKeydown}
  onpointermove={onPointerActivity}
  onpointerdown={onPointerActivity}
  transition:mFade={{ kind: 'view' }}
>
  <header class="bar">
    <span class="position">{t('viewer.position', { index: index + 1, count })}</span>
    <span class="title">{shownTitle}</span>
    {#if !isAudio && !isFile}
    <div class="tools" role="toolbar" aria-label={t('viewer.tools')}>
      <button class="btn icon ghost" type="button" aria-label={hint(t('viewer.zoomOut'), 'zoomOut')} onclick={() => zoomBy(false)}>
        <Icon name="minus" />
      </button>
      <span class="zoom" aria-live="polite">{Math.round(shownScale * 100)}%</span>
      <button class="btn icon ghost" type="button" aria-label={hint(t('viewer.zoomIn'), 'zoomIn')} onclick={() => zoomBy(true)}>
        <Icon name="plus" />
      </button>
      <button class="btn icon ghost" type="button" aria-label={hint(t('viewer.fit'), 'zoomFit')} onclick={() => imageView?.zoomTo(1)}>
        <Icon name="fit" />
      </button>
      <button class="btn icon ghost" type="button" aria-label={t('viewer.center')} title={t('viewer.center')} onclick={() => imageView?.center()}>
        <Icon name="center" />
      </button>
      <button class="btn icon ghost" type="button" aria-label={hint(t('viewer.rotate'), 'rotate')} onclick={() => (rotation += 90)}>
        <Icon name="refresh" />
      </button>
      <button
        class="btn icon ghost"
        type="button"
        aria-label={hint(t('viewer.pixelArt'), 'pixelArt')}
        aria-pressed={crispShown}
        onclick={() => (pixelArt = !crispShown)}
      >
        <Icon name="pixels" />
      </button>
      {#if !isVideo}
        <MenuButton icon="expand" label={hint(t('viewer.fullscreen'), 'fullscreen')} below align="end" groups={fullscreenGroups} onclick={toggleFullscreen} />
      {/if}
    </div>
    {/if}
    {#if !isTimed && !isFile}
      <button
        class="btn icon ghost"
        type="button"
        aria-label={hint(t(visitor ? 'compare.exit' : 'compare.start'), 'compare')}
        aria-pressed={visitor !== null}
        onclick={toggleCompare}
      >
        <Icon name="compare" />
      </button>
    {/if}
    {#if settings.advancedAvailable && !isAudio && !isFile}
      <button
        class="btn icon ghost"
        type="button"
        aria-label={hint(t('viewer.advanced'), 'advanced')}
        aria-pressed={settings.advancedOn}
        onclick={() => {
          settings.setAdvancedOn(!settings.advancedOn);
          if (settings.advancedOn) showInfo = true;
        }}
      >
        <Icon name="chart" />
      </button>
    {/if}
    {#if !item?.locked}
    <button
      class="btn icon ghost"
      type="button"
      aria-label={hint(t('viewer.toggleInfo'), 'info')}
      aria-pressed={showInfo}
      onclick={() => (showInfo = !showInfo)}
    >
      <Icon name="note" />
    </button>
    {/if}
    <button
      class="btn icon ghost"
      type="button"
      aria-label={t('viewer.close')}
      onclick={onClose}
    >
      <Icon name="close" />
    </button>
  </header>

  <div class="body">
    <div class="stage">
      <button
        class="nav prev"
        type="button"
        aria-label={`${t('viewer.prev')} (←, ${shortcuts.label('prevFile')})`}
        disabled={index <= 0}
        onclick={() => go(-1)}
      >
        <Icon name="chevron" size={28} />
      </button>
      {#if visitor && !isTimed}
        <div class="chip" role="status">
          <span class="chip-name">{t('compare.with', { name: visitor.title })}</span>
          <button class="btn ghost" type="button" onclick={() => (picking = true)}>{t('compare.change')}</button>
          <button class="btn ghost" type="button" onclick={() => (visitor = null)}>{t('compare.exit')}</button>
        </div>
      {/if}
      <div class="column">
        <div class="fit">
          {#if item}
            {#key item.id}
              <div class="frame" in:mFade={{ kind: 'micro' }}>
                {#if isAudio}
                <AudioView {item} info={audioInfo} view={settings.audioView} {controls} bind:video bind:failed={mediaFailed} ontap={() => controls.togglePlay()} />
                {:else if item.locked}
                <div class="locked"><UnlockPanel what={{ file: item }} onopen={() => void unlocked(item)} /></div>
                {:else if isFile}
                <FileView {item} />
                {:else}
                <ImageView
                  bind:this={imageView}
                  {item}
                  bind:zoom
                  bind:shown={shownScale}
                  bind:rotation
                  bind:video
                  bind:failed={mediaFailed}
                  {pixelArt}
                  bind:crispShown
                  fill={immersive}
                  zoomable={!immersive || !isMedia || settings.immersiveZoom}
                  visitor={isVideo ? null : visitor}
                  ontap={() => controls.togglePlay()}
                />
                {/if}
              </div>
            {/key}
          {/if}
        </div>
        {#if isMedia}
          {#if mediaFailed}
            <p class="unplayable" role="alert" in:mError>{t('viewer.videoFailed')}</p>
          {:else}
            <div class="dock">
              {#if equalizer.open && eqAvailable}
                <!-- Opens and closes by growing from nothing, pushing the controls down with it. -->
                <div class="eq-wrap" transition:mCollapse>
                  <EqPanel {equalizer} />
                </div>
              {/if}
              <VideoBar
                {controls}
                marks={marks.list}
                immersive={controls.immersive}
                onmark={addMark}
                onjump={jumpToMark}
                onfullscreen={toggleFullscreen}
                onfullscreenmode={setFullscreenMode}
                onframe={useFrame}
                gif={!isTimed}
                audio={isAudio}
                following={resume.following}
                onfollow={() => void toggleFollow()}
                oneq={eqAvailable ? () => (equalizer.open = !equalizer.open) : undefined}
                eqOpen={equalizer.open}
                view={settings.audioView}
                onview={(v) => settings.setAudioView(v)}
              />
            </div>
          {/if}
        {/if}
      </div>
      <button
        class="nav next"
        type="button"
        aria-label={`${t('viewer.next')} (→, ${shortcuts.label('nextFile')})`}
        disabled={index >= count - 1}
        onclick={() => go(1)}
      >
        <Icon name="chevron" size={28} />
      </button>
    </div>
    {#if showInfo && item && !item.locked}
      <aside class="info" aria-label={t('detail.label')} transition:mSidePanel>
        {#if editing}
          <div class="title-edit">
          <label class="title-label" for="viewer-title">{t('item.title.label')}</label>
          <!-- svelte-ignore a11y_autofocus -->
          <input
            id="viewer-title"
            class="input title-input"
            type="text"
            maxlength="200"
            autocomplete="off"
            spellcheck="false"
            autofocus
            aria-invalid={titleError !== ''}
            bind:value={draft}
            onkeydown={onTitleKey}
            onblur={() => (editing = false)}
          />
          <p class="hint">{t('item.title.hint', { file: item.name })}</p>
          <ErrorText text={titleError} small />
          </div>
        {:else}
          <div class="title-row">
            <h2>{shownTitle}</h2>
            <button
              class="btn icon ghost"
              type="button"
              title={t('item.title.title')}
              aria-label={t('item.title.title')}
              onclick={startEdit}
            >
              <Icon name="edit" size={16} />
            </button>
          </div>
        {/if}
        <ItemDetails {item}>
          {#snippet extra()}
            {#if settings.advancedAvailable && settings.advancedOn && item && !isAudio}
              <AdvancedInfo {item} video={isVideo && video instanceof HTMLVideoElement ? video : undefined} />
            {/if}
            {#if isAudio}
              <AudioTags info={audioInfo} />
            {/if}
            {#if isTimed}
              <MarkList marks={marks.list} onjump={jumpToMark} onrename={renameMark} onremove={removeMark} />
            {/if}
          {/snippet}
        </ItemDetails>
      </aside>
    {/if}
  </div>
  {#if picking && item}
    <ComparePicker
      startFolder={item.folderId}
      exclude={item.id}
      onpick={(picked) => {
        visitor = picked;
        picking = false;
      }}
      onclose={() => (picking = false)}
    />
  {/if}
</div>

<style>
  .locked {
    display: flex;
    height: 100%;
    padding: 24px;
    color: var(--text);
  }
  .viewer {
    /* One width for the song's panel, the equaliser and the player bar, so they line up. */
    --player-w: min(100%, 880px);
    position: fixed;
    inset: 0;
    z-index: 80;
    display: flex;
    flex-direction: column;
    background: rgb(6 8 14 / 0.96);
    color: #eef0f6;
    outline: none;
    /* Only the file's details can be selected; the picture, the bars and the arrows cannot. */
    user-select: none;
    -webkit-user-select: none;
  }
  .viewer :global(img),
  .viewer :global(canvas),
  .viewer :global(video) {
    -webkit-user-drag: none;
  }
  .info,
  .info :global(input),
  .info :global(textarea) {
    user-select: text;
    -webkit-user-select: text;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
  }
  .bar :global(.btn) {
    color: inherit;
  }
  .position {
    font-size: 12px;
    color: rgb(255 255 255 / 0.6);
    font-variant-numeric: tabular-nums;
  }
  .title {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  .body {
    display: flex;
    flex: 1;
    min-height: 0;
  }
  .chip {
    position: absolute;
    top: 6px;
    left: 50%;
    z-index: 4;
    display: flex;
    align-items: center;
    gap: 4px;
    max-width: calc(100% - 140px);
    padding: 2px 4px 2px 12px;
    border-radius: 999px;
    background: rgb(10 12 20 / 0.82);
    backdrop-filter: blur(12px);
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.1);
    font-size: 12.5px;
    translate: -50% 0;
  }
  .chip :global(.btn) {
    flex: none;
    height: 28px;
    padding: 0 10px;
    white-space: nowrap;
  }
  .chip-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .viewer.immersive .chip {
    display: none;
  }
  .stage {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    flex: 1;
    min-width: 0;
    padding: 12px 64px 32px;
  }
  /* The frame fits the free space and keeps the item's aspect ratio. */
  .column {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 10px;
    align-self: stretch;
    min-width: 0;
    min-height: 0;
  }
  .fit {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: center;
    width: 100%;
    min-height: 0;
    container-type: size;
  }
  .dock {
    display: contents;
  }
  .eq-wrap {
    width: 100%;
  }
  /* Immersive: the video takes the screen; the title bar and the controls float over it and fade when still. */
  .viewer.immersive .info,
  .viewer.immersive .nav {
    display: none;
  }
  .viewer.immersive .stage {
    padding: 0;
  }
  .viewer.immersive .column {
    gap: 0;
  }
  .viewer.immersive > .bar {
    position: absolute;
    inset: 0 0 auto;
    z-index: 2;
    background: linear-gradient(rgb(0 0 0 / 0.65), transparent);
  }
  .viewer.immersive .dock {
    position: absolute;
    inset: auto 0 0;
    z-index: 2;
    display: block;
    /* A soft shade under the bar, for any video. */
    padding: 48px 16px 16px;
    background: linear-gradient(transparent, rgb(0 0 0 / 0.55));
  }
  .viewer.immersive > .bar,
  .viewer.immersive .dock {
    transition: opacity var(--m-view) ease-out;
  }
  .viewer.idle {
    cursor: none;
  }
  .viewer.idle > .bar,
  .viewer.idle .dock {
    opacity: 0;
    pointer-events: none;
  }
  .unplayable {
    margin: 0;
    text-align: center;
    color: rgb(255 255 255 / 0.75);
  }
  .frame {
    width: 100%;
    height: 100%;
  }
  .tools {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .tools [aria-pressed='true'] {
    background: rgb(255 255 255 / 0.16);
  }
  .zoom {
    min-width: 56px;
    font-size: 12px;
    text-align: center;
    font-variant-numeric: tabular-nums;
    color: rgb(255 255 255 / 0.7);
  }
  .nav {
    position: absolute;
    top: 50%;
    display: inline-flex;
    padding: 10px;
    border: 0;
    border-radius: 999px;
    background: rgb(255 255 255 / 0.08);
    color: inherit;
    transform: translateY(-50%);
    cursor: pointer;
  }
  .nav:hover:not(:disabled) {
    background: rgb(255 255 255 / 0.16);
  }
  .nav:disabled {
    opacity: 0.25;
    cursor: default;
  }
  .prev {
    left: 12px;
  }
  .prev :global(svg) {
    transform: rotate(180deg);
  }
  .next {
    right: 12px;
  }
  .info {
    flex: none;
    width: 300px;
    padding: 8px 20px 20px;
    overflow: auto;
    overscroll-behavior: contain;
    border-left: 1px solid rgb(255 255 255 / 0.08);
    background: var(--surface-1);
    color: var(--text);
  }
  .title-row {
    display: flex;
    align-items: flex-start;
    gap: 4px;
  }
  .title-row h2 {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  /* The title being edited: a label, the field, then the help in a quieter voice, set apart from the details. */
  .title-edit {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 8px 0 22px;
    padding-bottom: 18px;
    border-bottom: 1px solid rgb(255 255 255 / 0.08);
  }
  .title-label {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-3);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .title-input {
    width: 100%;
    font-size: 14px;
  }
  .title-edit .hint {
    margin: 2px 0 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--text-3);
    overflow-wrap: anywhere;
  }
  .info h2 {
    margin: 4px 0 16px;
    font-size: 17px;
  }
  @media (max-width: 760px) {
    .body {
      flex-direction: column;
    }
    .stage {
      padding: 8px 8px 16px;
    }
    .nav {
      top: auto;
      bottom: 8px;
      transform: none;
    }
    .info {
      width: auto;
      max-height: 40%;
      border-left: 0;
      border-top: 1px solid rgb(255 255 255 / 0.08);
    }
  }
</style>
