<script lang="ts">
  /**
   * Controls under a video. They are our own, not the browser's, so the video itself is free for the wheel (zoom)
   * and the drag. Buttons that hide more choices open a panel with a right click (see MenuButton). All of them read
   * and change a `VideoControls`, the same one the viewer's keys use.
   */
  import MenuButton, { type MenuGroup } from './MenuButton.svelte';
  import Icon from './Icon.svelte';
  import MarkPin from './MarkPin.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { mFade } from '../lib/motion/transitions';
  import { hint } from '../lib/state/shortcuts.svelte';
  import type { VideoMark } from '../lib/api/types';
  import { formatDuration } from '../lib/format';
  import { SKIPS, type VideoControls } from '../lib/video-controls.svelte';
  import { AUDIO_VIEWS, type AudioView } from '../lib/state/settings.svelte';
  import { SPEED_STEPS, formatRate, parseTime } from '../lib/player-math';
  import { tip } from '../lib/tooltip';

  let {
    controls,
    marks,
    onmark,
    following = false,
    onfollow,
    oneq,
    eqOpen = false,
    onjump,
    immersive,
    onfullscreen,
    onfullscreenmode,
    onframe,
    gif = false,
    audio = false,
    view = 'wave',
    onview,
  }: {
    controls: VideoControls;
    /** The moments flagged in this video, earliest first. */
    marks: VideoMark[];
    onmark: () => void;
    /** The user wants this file to open where it stopped. */
    following?: boolean;
    onfollow?: () => void;
    /** Opens or closes the equalizer; undefined when this file has none (a video outside the advanced mode). */
    oneq?: () => void;
    eqOpen?: boolean;
    onjump: (mark: VideoMark) => void;
    /** The remembered kind of full screen: false is the viewer as it is, true hides the controls when still. */
    immersive: boolean;
    onfullscreen: () => void;
    onfullscreenmode: (immersive: boolean) => void;
    onframe: () => void;
    /** An animated GIF: no sound, no marks and no frame as thumbnail. */
    gif?: boolean;
    /** A song: no picture, so no frame steps, no frame as thumbnail and no full screen. */
    audio?: boolean;
    /** How a song is drawn, and the choice of another. */
    view?: AudioView;
    onview?: (view: AudioView) => void;
  } = $props();

  const VIEW_ICONS = { wave: 'viewWave', spectrum: 'viewSpectrum', live: 'viewLive', liveWave: 'viewLiveWave', realWave: 'viewRealWave', bands: 'viewBands' } as const;
  const viewGroups = $derived<MenuGroup[]>([
    {
      columns: 3,
      iconOnly: true,
      items: AUDIO_VIEWS.map((v) => ({
        id: v,
        icon: VIEW_ICONS[v],
        label: t(`audio.view.${v}`),
        checked: v === view,
        onselect: () => onview?.(v),
      })),
    },
  ]);

  const c = $derived(controls);
  const rate = $derived(formatRate(c.rate));

  // Narrow: the secondary controls fold into one panel opened by a "more" button.
  const COMPACT_BELOW = 560;
  let barWidth = $state(900);
  const compact = $derived(barWidth < COMPACT_BELOW);
  let moreOpen = $state(false);
  let moreButton = $state<HTMLButtonElement>();
  let morePanel = $state<HTMLDivElement>();
  /** Which page of the panel is showing: the list of categories, or one category's choices. */
  let page = $state<'root' | 'speed' | 'loop' | 'view' | 'frame'>('root');
  const pageTitle = $derived(
    page === 'speed' ? t('viewer.more.speed') : page === 'loop' ? t('viewer.more.loop') : page === 'view' ? t('viewer.more.view') : t('viewer.more.frames'),
  );
  $effect(() => {
    if (!compact) moreOpen = false;
  });
  $effect(() => {
    if (!moreOpen) page = 'root';
  });

  function widthOf(node: HTMLElement): () => void {
    const observer = new ResizeObserver(([entry]) => (barWidth = entry?.contentRect.width ?? barWidth));
    observer.observe(node);
    return () => observer.disconnect();
  }

  function pressOutside(event: PointerEvent): void {
    if (!moreOpen) return;
    const target = event.target as Node | null;
    if (target && (moreButton?.contains(target) || morePanel?.contains(target))) return;
    moreOpen = false;
  }

  function moreKey(event: KeyboardEvent): void {
    if (event.key !== 'Escape' || !moreOpen) return;
    event.preventDefault();
    event.stopPropagation();
    // Escape steps back out of a category first, then closes.
    if (page !== 'root') {
      page = 'root';
      return;
    }
    moreOpen = false;
    moreButton?.focus();
  }

  /** Runs a choice from the panel. The ones that leave the controls (full screen, a view) close it too. */
  function pick(action: () => void, closes = false): void {
    action();
    if (closes) moreOpen = false;
  }
  let jumpText = $state('');
  let jumpBad = $state(false);

  function openJump(): void {
    jumpText = formatDuration(c.time * 1000);
    jumpBad = false;
    c.jumping = true;
  }

  function focusSelect(node: HTMLInputElement): void {
    node.focus();
    node.select();
  }

  function onJumpKey(event: KeyboardEvent): void {
    // The viewer's own shortcuts must not see what is typed here.
    event.stopPropagation();
    if (event.key === 'Escape') {
      event.preventDefault();
      c.jumping = false;
    } else if (event.key === 'Enter') {
      event.preventDefault();
      const time = parseTime(jumpText);
      if (time === null || time > c.length) {
        jumpBad = true;
        return;
      }
      if (!c.canSeek(time)) {
        jumpBad = true;
        return;
      }
      c.seek(time);
      c.jumping = false;
    } else jumpBad = false;
  }

  const left = $derived(c.length > 0 ? c.time / c.length : 0);
  const sectionA = $derived(c.length > 0 && c.section.a !== null ? c.section.a / c.length : null);
  const sectionB = $derived(c.length > 0 && c.section.b !== null ? c.section.b / c.length : null);
  const sectionOn = $derived(c.section.a !== null && c.section.b !== null && c.section.b > c.section.a);

  // Dragging a mark of the section.
  let dragging = $state<'a' | 'b' | null>(null);
  let track = $state<HTMLDivElement>();

  /** The time under the pointer. The slider's handle is 12px wide, so its travel is the width minus that. */
  function timeAt(event: PointerEvent): number {
    const rect = track?.getBoundingClientRect();
    if (!rect || rect.width <= 12) return 0;
    const share = (event.clientX - rect.left - 6) / (rect.width - 12);
    return Math.min(1, Math.max(0, share)) * c.length;
  }

  function startDrag(event: PointerEvent, edge: 'a' | 'b'): void {
    if (event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    dragging = edge;
  }

  function drag(event: PointerEvent, edge: 'a' | 'b'): void {
    if (dragging === edge) c.setEdge(edge, timeAt(event));
  }

  function endDrag(): void {
    dragging = null;
  }

  function nudgeEdge(event: KeyboardEvent, edge: 'a' | 'b'): void {
    const step = event.key === 'ArrowLeft' ? -1 : event.key === 'ArrowRight' ? 1 : 0;
    if (!step) return;
    // The viewer's own arrows (previous and next item) must not take these.
    event.preventDefault();
    event.stopPropagation();
    c.setEdge(edge, (c.section[edge] ?? 0) + step * (event.shiftKey ? 5 : 1));
  }

  const skipGroups = (dir: 1 | -1): MenuGroup[] => [
    {
      items: SKIPS.map((s) => ({
        id: String(s),
        icon: dir === 1 ? 'fast' : 'rewind',
        label: t('viewer.skip.seconds', { s }),
        checked: c.skip === s,
        onselect: () => {
          c.setSkip(s);
          c.skipBy(dir * s);
        },
      })),
    },
  ];

  const volumeGroups = $derived<MenuGroup[]>([
    {
      items: [
        { id: 'mute', icon: 'mute', label: t('viewer.volume.silent'), checked: c.shownLevel === 0, onselect: () => c.setLevel(0) },
        ...[0.25, 0.5, 0.75, 1].map((level) => ({
          id: String(level),
          icon: 'volume' as const,
          label: `${level * 100}%`,
          checked: Math.abs(c.shownLevel - level) < 0.01,
          onselect: () => c.setLevel(level),
        })),
      ],
    },
  ]);

  const speedGroups = $derived<MenuGroup[]>([
    {
      columns: 4,
      items: SPEED_STEPS.map((s) => ({
        id: String(s),
        label: formatRate(s),
        checked: Math.abs(c.rate - s) < 0.005,
        onselect: () => c.setRate(s),
      })),
    },
    ...(gif ? [] : [pitchGroup()]),
  ]);

  function pitchGroup(): MenuGroup {
    return {
      items: [
        { id: 'keep', icon: 'audio', label: t('viewer.pitch.keep'), checked: c.keepPitch, onselect: () => c.setKeepPitch(true) },
        { id: 'free', icon: 'wave', label: t('viewer.pitch.free'), checked: !c.keepPitch, onselect: () => c.setKeepPitch(false) },
      ],
    };
  }

  const loopGroups = $derived<MenuGroup[]>([
    {
      items: [
        { id: 'a', icon: 'markStart', label: t('viewer.loop.markStart'), onselect: () => c.markStartHere() },
        { id: 'b', icon: 'markEnd', label: t('viewer.loop.markEnd'), onselect: () => c.markEndHere() },
        { id: 'clear', icon: 'close', label: t('viewer.loop.clear'), onselect: () => c.clearSection() },
      ],
    },
    {
      items: [
        {
          id: 'confine',
          icon: 'lock',
          label: t('viewer.loop.confine'),
          checked: c.confined,
          onselect: () => c.setConfined(!c.confined),
        },
        {
          id: 'all',
          icon: 'repeat',
          label: t('viewer.loop.all'),
          checked: c.repeatAll,
          onselect: () => c.setRepeatAll(!c.repeatAll),
        },
      ],
    },
  ]);

  const fullscreenGroups = $derived<MenuGroup[]>([
    {
      items: [
        { id: 'window', icon: 'expand', label: t('viewer.fullscreen.window'), checked: !immersive, onselect: () => onfullscreenmode(false) },
        { id: 'immersive', icon: 'eye', label: hint(t('viewer.fullscreen.immersive'), 'immersive'), checked: immersive, onselect: () => onfullscreenmode(true) },
      ],
    },
  ]);

  const loopLabel = $derived(
    c.section.a === null
      ? t('viewer.loop.setStart')
      : c.section.b === null
        ? t('viewer.loop.setEnd')
        : t('viewer.loop.moveNearest'),
  );
</script>

<svelte:window onpointerdown={pressOutside} />

<div class={['bar', { compact }]} role="group" aria-label={t('viewer.controls')} {@attach widthOf}>
  <div class="row">
    {#if c.jumping}
      <input
        class="time-input"
        type="text"
        inputmode="decimal"
        autocomplete="off"
        spellcheck="false"
        aria-label={t('viewer.goto')}
        aria-invalid={jumpBad}
        placeholder={formatDuration(c.length * 1000)}
        {@attach focusSelect}
        bind:value={jumpText}
        onkeydown={onJumpKey}
        onblur={() => (c.jumping = false)}
      />
    {:else}
      <button class="time" type="button" title={hint(t('viewer.goto'), 'goto')} aria-label={hint(t('viewer.goto'), 'goto')} onclick={openJump}>
        {formatDuration(c.time * 1000)}
      </button>
    {/if}
    <div class="track" bind:this={track}>
      {#if sectionOn && sectionA !== null && sectionB !== null}
        <span class="section" style:--a={sectionA} style:--b={sectionB} aria-hidden="true"></span>
      {/if}
      <input
        class="line"
        type="range"
        min="0"
        max={c.length || 1}
        step="0.01"
        value={c.time}
        aria-label={t('viewer.timeline')}
        style:--done={`${left * 100}%`}
        onpointerdown={(e) => {
          // Confined: a press outside the section is not a press at all, so the handle does not stop following.
          if (!c.canSeek(timeAt(e))) e.preventDefault();
          else c.scrub(true);
        }}
        onmousedown={(e) => {
          if (!c.canSeek(timeAt(e as unknown as PointerEvent))) e.preventDefault();
        }}
        onpointerup={() => c.scrub(false)}
        onpointercancel={() => c.scrub(false)}
        oninput={(e) => {
          c.seek(Number(e.currentTarget.value));
          // A jump refused by the confined section leaves the handle where the video is.
          e.currentTarget.value = String(c.time);
        }}
      />
      <!-- A pin for each flagged moment, numbered as in the list of the details panel. -->
      {#each marks as mark, i (mark.id)}
        {#if c.length > 0 && mark.atMs / 1000 <= c.length}
          <button
            class="pin"
            type="button"
            style:--at={mark.atMs / 1000 / c.length}
            title={t('viewer.mark.goto', { name: mark.name || t('viewer.mark.default', { n: i + 1 }), time: formatDuration(mark.atMs) })}
            aria-label={t('viewer.mark.goto', { name: mark.name || t('viewer.mark.default', { n: i + 1 }), time: formatDuration(mark.atMs) })}
            onclick={() => onjump(mark)}
          >
            <MarkPin n={i + 1} size={18} />
          </button>
        {/if}
      {/each}
      <!-- Holding a mark of the section moves the mark; it is not a click on the timeline. -->
      {#each [{ edge: 'a', at: sectionA, name: 'viewer.loop.startMark' }, { edge: 'b', at: sectionB, name: 'viewer.loop.endMark' }] as const as handle (handle.edge)}
        {#if handle.at !== null}
          <div
            class={['edge', { dragging: dragging === handle.edge }]}
            style:--at={handle.at}
            role="slider"
            tabindex="0"
            aria-label={t(handle.name)}
            aria-valuemin="0"
            aria-valuemax={c.length}
            aria-valuenow={c.section[handle.edge] ?? 0}
            aria-valuetext={formatDuration((c.section[handle.edge] ?? 0) * 1000)}
            onpointerdown={(e) => startDrag(e, handle.edge)}
            onpointermove={(e) => drag(e, handle.edge)}
            onpointerup={endDrag}
            onpointercancel={endDrag}
            onkeydown={(e) => nudgeEdge(e, handle.edge)}
          ></div>
        {/if}
      {/each}
    </div>
    <button class="time end" type="button" title={t('viewer.remaining')} aria-pressed={c.remaining} onclick={() => c.toggleRemaining()}>
      {c.remaining ? '-' + formatDuration(Math.max(0, c.length - c.time) * 1000) : formatDuration(c.length * 1000)}
    </button>
  </div>

  {#if compact}
    <div class="row compact-row">
      <button class="btn icon ghost play" type="button" aria-label={hint(t(c.paused ? 'viewer.play' : 'viewer.pause'), 'playPause')} onclick={() => c.togglePlay()}>
        <Icon name={c.paused ? 'play' : 'pause'} size={20} />
      </button>
      <MenuButton icon="rewind" text={`${c.skip}s`} label={hint(t('viewer.skip.back', { s: c.skip }), 'skipBack')} groups={skipGroups(-1)} onclick={() => c.skipBy(-c.skip)} />
      <MenuButton icon="fast" text={`${c.skip}s`} label={hint(t('viewer.skip.forward', { s: c.skip }), 'skipForward')} groups={skipGroups(1)} onclick={() => c.skipBy(c.skip)} />
      {#if !gif}<MenuButton icon="pin" label={hint(t('viewer.mark.add'), 'mark')} onclick={onmark} />{/if}
      <span class="spacer"></span>
      {#if !gif}
        <MenuButton
          icon={c.shownLevel === 0 ? 'mute' : 'volume'}
          label={hint(t(c.muted ? 'viewer.unmute' : 'viewer.mute'), 'mute')}
          groups={volumeGroups}
          onclick={() => c.toggleMute()}
        />
      {/if}
      <div class="more-wrap">
        <button
          bind:this={moreButton}
          class={['btn icon ghost', { on: moreOpen || sectionOn || Math.abs(c.rate - 1) > 0.005 || eqOpen }]}
          type="button"
          aria-haspopup="true"
          aria-expanded={moreOpen}
          title={t('viewer.more')}
          aria-label={t('viewer.more')}
          onclick={() => (moreOpen = !moreOpen)}
        >
          <Icon name="more" />
        </button>
        {#if moreOpen}
          <!-- svelte-ignore a11y_no_noninteractive_element_interactions (Escape closes the panel) -->
          <div bind:this={morePanel} class="more" style:--panel-h={audio ? '256px' : '316px'} role="group" aria-label={t('viewer.more')} onkeydown={moreKey}>
            {#key page}
              <div class="more-page" in:mFade>
                {#if page === 'root'}
                  <button type="button" class="more-item" onclick={() => (page = 'speed')}>
                    <Icon name="speed" size={16} /><span class="label">{t('viewer.more.speed')}</span><span class="value">{rate}</span><Icon name="chevron" size={14} />
                  </button>
                  <button type="button" class="more-item" onclick={() => (page = 'loop')}>
                    <Icon name="section" size={16} /><span class="label">{t('viewer.more.loop')}</span><span class="value">{sectionOn || c.repeatAll ? t('viewer.more.on') : ''}</span><Icon name="chevron" size={14} />
                  </button>
                  {#if audio}
                    <button type="button" class="more-item" onclick={() => (page = 'view')}>
                      <Icon name={VIEW_ICONS[view]} size={16} /><span class="label">{t('viewer.more.view')}</span><span class="value">{t(`audio.view.${view}`)}</span><Icon name="chevron" size={14} />
                    </button>
                  {:else}
                    <button type="button" class="more-item" onclick={() => (page = 'frame')}>
                      <Icon name="frameNext" size={16} /><span class="label">{t('viewer.more.frames')}</span><Icon name="chevron" size={14} />
                    </button>
                    <button type="button" class={['more-item', { on: c.reverse }]} aria-pressed={c.reverse} onclick={() => pick(() => c.setReverse(!c.reverse))}>
                      <Icon name="reverse" size={16} /><span class="label">{t('viewer.more.reverse')}</span>{#if c.reverse}<Icon name="check" size={14} />{/if}
                    </button>
                  {/if}
                  {#if !gif && onfollow}
                    <button type="button" class={['more-item', { on: following }]} aria-pressed={following} onclick={() => pick(onfollow)}>
                      <Icon name="follow" size={16} /><span class="label">{t('viewer.more.follow')}</span>{#if following}<Icon name="check" size={14} />{/if}
                    </button>
                  {/if}
                  {#if oneq}
                    <button type="button" class={['more-item', { on: eqOpen }]} aria-pressed={eqOpen} onclick={() => pick(oneq, true)}>
                      <Icon name="equalizer" size={16} /><span class="label">{t('eq.title')}</span>{#if eqOpen}<Icon name="check" size={14} />{/if}
                    </button>
                  {/if}
                  {#if !gif && !audio}
                    <button type="button" class="more-item" onclick={() => pick(onframe, true)}>
                      <Icon name="camera" size={16} /><span class="label">{t('viewer.more.thumb')}</span>
                    </button>
                  {/if}
                  {#if !audio}
                    <button type="button" class="more-item" onclick={() => pick(onfullscreen, true)}>
                      <Icon name="expand" size={16} /><span class="label">{t('viewer.fullscreen')}</span>
                    </button>
                  {/if}
                {:else}
                  <button type="button" class="more-back" onclick={() => (page = 'root')}>
                    <Icon name="chevron" size={14} />{pageTitle}
                  </button>
                  {#if page === 'speed'}
                    {#each speedGroups as group}
                      <div class="more-grid" style:--cols={group.columns ?? 1}>
                        {#each group.items as item (item.id)}
                          <button type="button" class={['more-item', { on: item.checked, chip: !item.icon }]} aria-pressed={item.checked} onclick={() => pick(item.onselect)}>
                            {#if item.icon}<Icon name={item.icon} size={16} />{/if}
                            {item.label}
                          </button>
                        {/each}
                      </div>
                    {/each}
                  {:else if page === 'loop'}
                    {#each loopGroups as group}
                      <div class="more-grid" style:--cols={1}>
                        {#each group.items as item (item.id)}
                          <button type="button" class={['more-item', { on: item.checked }]} aria-pressed={item.checked} onclick={() => pick(item.onselect)}>
                            {#if item.icon}<Icon name={item.icon} size={16} />{/if}
                            {item.label}
                          </button>
                        {/each}
                      </div>
                    {/each}
                  {:else if page === 'view'}
                    {#each viewGroups as group}
                      <div class="more-grid" style:--cols={3}>
                        {#each group.items as item (item.id)}
                          <button
                            type="button"
                            class={['more-item', 'chip', { on: item.checked }]}
                            aria-pressed={item.checked}
                            aria-label={item.label}
                            onclick={() => pick(item.onselect)}
                            {@attach tip(item.label, 200)}
                          >
                            {#if item.icon}<Icon name={item.icon} size={20} />{/if}
                          </button>
                        {/each}
                      </div>
                    {/each}
                  {:else if page === 'frame'}
                    <button type="button" class="more-item" onclick={() => pick(() => c.step(-1))}><Icon name="framePrev" size={16} />{t('viewer.frame.prev')}</button>
                    <button type="button" class="more-item" onclick={() => pick(() => c.step(1))}><Icon name="frameNext" size={16} />{t('viewer.frame.next')}</button>
                  {/if}
                {/if}
              </div>
            {/key}
          </div>
        {/if}
      </div>
    </div>
  {:else}
  <div class="row controls">
    <div class="group">
      <button class="btn icon ghost play" type="button" aria-label={hint(t(c.paused ? 'viewer.play' : 'viewer.pause'), 'playPause')} onclick={() => c.togglePlay()}>
        <Icon name={c.paused ? 'play' : 'pause'} size={20} />
      </button>
      <MenuButton icon="toStart" label={t('viewer.toStart')} onclick={() => c.seek(0)} />
      {#if !audio}<MenuButton icon="reverse" label={hint(t(c.reverse ? 'viewer.reverse.off' : 'viewer.reverse.on'), 'reverse')} active={c.reverse} onclick={() => c.setReverse(!c.reverse)} />{/if}
      <MenuButton
        icon="rewind"
        text={`${c.skip}s`}
        label={hint(t('viewer.skip.back', { s: c.skip }), 'skipBack')}
        groups={skipGroups(-1)}
        onclick={() => c.skipBy(-c.skip)}
      />
      <MenuButton
        icon="fast"
        text={`${c.skip}s`}
        label={hint(t('viewer.skip.forward', { s: c.skip }), 'skipForward')}
        groups={skipGroups(1)}
        onclick={() => c.skipBy(c.skip)}
      />
      <MenuButton icon="toEnd" label={t('viewer.toEnd')} onclick={() => c.seek(c.length)} />
      {#if !audio}
        <MenuButton icon="framePrev" label={hint(t('viewer.frame.prev'), 'framePrev')} onclick={() => c.step(-1)} />
        <MenuButton icon="frameNext" label={hint(t('viewer.frame.next'), 'frameNext')} onclick={() => c.step(1)} />
      {/if}
      {#if !gif}<MenuButton icon="pin" label={hint(t('viewer.mark.add'), 'mark')} onclick={onmark} />{/if}
      {#if !gif && onfollow}
        <MenuButton icon="follow" label={t(following ? 'viewer.follow.off' : 'viewer.follow.on')} active={following} pressed={following} onclick={onfollow} />
      {/if}
    </div>

    <div class="group">
      <MenuButton
        icon="repeat"
        label={t(c.repeatAll ? 'viewer.repeat.off' : 'viewer.repeat.on')}
        active={c.repeatAll}
        pressed={c.repeatAll}
        onclick={() => c.setRepeatAll(!c.repeatAll)}
      />
      <MenuButton
        icon="section"
        label={hint(loopLabel, 'section')}
        active={sectionOn || c.repeatAll}
        groups={loopGroups}
        onclick={() => c.touchSection()}
      />
      {#if !gif}
      <MenuButton
        icon={c.shownLevel === 0 ? 'mute' : 'volume'}
        label={hint(t(c.muted ? 'viewer.unmute' : 'viewer.mute'), 'mute')}
        groups={volumeGroups}
        onclick={() => c.toggleMute()}
      />
      <input
        class="volume"
        type="range"
        min="0"
        max="1"
        step="0.01"
        value={c.shownLevel}
        aria-label={t('viewer.volume')}
        aria-valuetext={`${Math.round(c.shownLevel * 100)}%`}
        style:--done={`${c.shownLevel * 100}%`}
        oninput={(e) => c.setLevel(Number(e.currentTarget.value))}
      />
      {/if}
      <MenuButton
        icon="speed"
        text={rate}
        label={t('viewer.speed', { rate })}
        active={Math.abs(c.rate - 1) > 0.005}
        align="end"
        groups={speedGroups}
        onclick={() => c.cycleRate()}
      />
      {#if audio}
        <MenuButton
          icon={VIEW_ICONS[view]}
          label={t('audio.view', { view: t(`audio.view.${view}`) })}
          groups={viewGroups}
          align="end"
          onclick={() => onview?.(AUDIO_VIEWS[(AUDIO_VIEWS.indexOf(view) + 1) % AUDIO_VIEWS.length] ?? 'wave')}
        />
      {/if}
      {#if oneq}<MenuButton icon="equalizer" label={t('eq.title')} active={eqOpen} pressed={eqOpen} onclick={oneq} />{/if}
      {#if !gif && !audio}<MenuButton icon="camera" label={t('viewer.frameThumb')} onclick={onframe} />{/if}
      {#if !audio}<MenuButton icon="expand" label={hint(t('viewer.fullscreen'), 'fullscreen')} align="end" groups={fullscreenGroups} onclick={onfullscreen} />{/if}
    </div>
  </div>
  {/if}
</div>

<style>
  .bar {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: var(--player-w, min(100%, 880px));
    margin: 0 auto;
    /* The extra room above the timeline is for the pins of the marks. */
    padding: 20px 10px 4px;
    border-radius: var(--radius-m);
    /* Dark and blurred enough to read over any video, bright or dark. */
    background: rgb(10 12 20 / 0.82);
    backdrop-filter: blur(16px) saturate(1.2);
    box-shadow: 0 6px 24px rgb(0 0 0 / 0.45), inset 0 0 0 1px rgb(255 255 255 / 0.08);
    color: #f2f4fa;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .controls {
    justify-content: space-between;
  }
  .group {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  /* A narrow bar keeps one row: play, the skips and a mark, then volume and a button for all the rest. */
  .compact-row {
    gap: 2px;
  }
  .compact-row :global(.btn.on) {
    background: rgb(255 255 255 / 0.14);
  }
  .compact-row .play {
    margin-right: 4px;
  }
  .spacer {
    flex: 1;
  }
  .more-wrap {
    position: relative;
  }
  .more {
    position: absolute;
    right: 0;
    bottom: calc(100% + 10px);
    z-index: 5;
    box-sizing: border-box;
    width: min(250px, calc(100vw - 32px));
    /* One size for every page, so it does not jump while sliding from one to the next. */
    height: min(var(--panel-h, 316px), calc(100vh - 170px));
    padding: 6px;
    overflow: hidden;
    border-radius: var(--radius-m);
    background: rgb(14 16 26 / 0.97);
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.5), inset 0 0 0 1px rgb(255 255 255 / 0.1);
  }
  .more-page {
    display: flex;
    flex-direction: column;
    gap: 2px;
    height: 100%;
    overflow-y: auto;
    scrollbar-width: none;
  }
  .more-back {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 4px;
    padding: 8px;
    border: 0;
    border-bottom: 1px solid rgb(255 255 255 / 0.1);
    border-radius: var(--radius-s) var(--radius-s) 0 0;
    background: none;
    color: #fff;
    font: inherit;
    font-size: 13px;
    font-weight: 600;
    text-align: left;
    cursor: pointer;
  }
  .more-back :global(svg) {
    rotate: 180deg;
  }
  .more-back:hover,
  .more-back:focus-visible {
    background: rgb(255 255 255 / 0.08);
    outline: none;
  }
  .more-item .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .more-item .value {
    color: rgb(255 255 255 / 0.55);
    font-size: 12px;
    white-space: nowrap;
  }
  .more-grid {
    display: grid;
    grid-template-columns: repeat(var(--cols, 1), minmax(0, 1fr));
    gap: 2px;
  }
  .more-item {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding: 7px 8px;
    border: 0;
    border-radius: var(--radius-s);
    background: none;
    color: rgb(255 255 255 / 0.85);
    font: inherit;
    font-size: 13px;
    text-align: left;
    cursor: pointer;
  }
  .more-item.chip {
    justify-content: center;
    padding: 6px 4px;
    text-align: center;
  }
  .more-item:hover,
  .more-item:focus-visible {
    background: rgb(255 255 255 / 0.1);
    color: #fff;
    outline: none;
  }
  .more-item.on {
    color: #fff;
    background: color-mix(in srgb, var(--accent) 32%, transparent);
  }
  .group :global(.btn),
  .play {
    color: inherit;
  }
  /* A button that is switched on shows it: the accent colour and a soft pill behind it. */
  .group :global(.control.active),
  .compact-row :global(.control.active) {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 22%, transparent);
  }
  .play {
    width: 36px;
    height: 32px;
  }
  .time {
    min-width: 44px;
    padding: 0;
    border: 0;
    background: none;
    font: inherit;
    font-size: 12.5px;
    font-variant-numeric: tabular-nums;
    text-align: center;
    color: rgb(255 255 255 / 0.9);
  }
  .time-input {
    width: 64px;
    padding: 1px 4px;
    border: 1px solid var(--accent);
    border-radius: 4px;
    background: rgb(0 0 0 / 0.4);
    font: inherit;
    font-size: 12.5px;
    font-variant-numeric: tabular-nums;
    text-align: center;
    color: #fff;
    outline: none;
  }
  .time-input[aria-invalid='true'] {
    border-color: var(--danger);
  }
  button.time {
    cursor: pointer;
    border-radius: 4px;
  }
  button.time:hover {
    color: #fff;
  }
  .track {
    position: relative;
    flex: 1;
    min-width: 80px;
    display: flex;
    align-items: center;
  }
  .line {
    flex: 1;
    min-width: 0;
  }
  /* The repeated section: a band on the timeline and a tick at each end. */
  .section {
    position: absolute;
    left: calc(6px + var(--a) * (100% - 12px));
    width: calc((var(--b) - var(--a)) * (100% - 12px));
    height: 8px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--accent) 38%, transparent);
    pointer-events: none;
  }
  /* A pin stands on the timeline with its tip at the moment it marks. */
  .pin {
    position: absolute;
    left: calc(6px + var(--at) * (100% - 12px) - 7px);
    bottom: calc(50% + 2px);
    z-index: 1;
    display: block;
    width: 14px;
    padding: 0;
    border: 0;
    background: none;
    cursor: pointer;
    transform-origin: 50% 100%;
    transition: transform var(--m-micro) ease-out;
  }
  .pin:hover,
  .pin:focus-visible {
    transform: scale(1.25);
    outline: none;
  }
  /* A wide, invisible grip around a thin line, so the mark is easy to take hold of. */
  .edge {
    position: absolute;
    left: calc(6px + var(--at) * (100% - 12px) - 7px);
    width: 14px;
    height: 22px;
    cursor: ew-resize;
    touch-action: none;
  }
  .edge::before {
    content: '';
    position: absolute;
    left: 6px;
    top: 5px;
    width: 2px;
    height: 12px;
    border-radius: 1px;
    background: var(--accent);
    transition: transform var(--m-micro) ease-out;
  }
  .edge:hover::before,
  .edge.dragging::before {
    transform: scaleX(2);
  }
  .edge:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
    border-radius: 3px;
  }
  .volume {
    width: 72px;
  }
  input[type='range'] {
    appearance: none;
    height: 18px;
    margin: 0;
    background: transparent;
    cursor: pointer;
  }
  input[type='range']::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 2px;
    background: linear-gradient(to right, var(--accent) var(--done), rgb(255 255 255 / 0.22) var(--done));
  }
  input[type='range']::-webkit-slider-thumb {
    appearance: none;
    width: 12px;
    height: 12px;
    margin-top: -4px;
    border-radius: 50%;
    border: 0;
    background: #fff;
    transition: transform var(--m-micro) ease-out;
  }
  input[type='range']:hover::-webkit-slider-thumb {
    transform: scale(1.2);
  }
  input[type='range']:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
</style>
