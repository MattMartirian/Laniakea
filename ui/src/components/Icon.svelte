<script lang="ts" module>
  // 24x24 stroke icons. Paths are drawn for this project (no icon font, no network).
  const PATHS = {
    folder: 'M3 6.5A1.5 1.5 0 0 1 4.5 5h4.6l2 2h8.4A1.5 1.5 0 0 1 21 8.5v9a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 17.5z',
    lock: 'M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3',
    unlock: 'M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 6.8-1.2',
    help: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM9.7 9.5a2.4 2.4 0 1 1 3.4 2.2c-.7.4-1.1.9-1.1 1.8M12 17h.01',
    eye: 'M3 12s3.5-6 9-6 9 6 9 6-3.5 6-9 6-9-6-9-6zM12 9.5a2.5 2.5 0 1 1 0 5 2.5 2.5 0 0 1 0-5z',
    hidden: 'M3 12s3.5-6 9-6c1.6 0 3 .5 4.2 1.2M21 12s-3.5 6-9 6c-1.6 0-3-.5-4.2-1.2M4 4l16 16',
    chevron: 'M9 6l6 6-6 6',
    search: 'M11 4a7 7 0 1 1 0 14 7 7 0 0 1 0-14zM16.5 16.5L21 21',
    tag: 'M3 12V4h8l9 9-8 8zM7.5 7.5h.01',
    // 8-tooth gear generated from exact polar coordinates (outer r 10.2, root r 7.4).
    gear: 'M10.02 4.87L10.32 1.94A10.2 10.2 0 0 1 13.68 1.94L13.98 4.87A7.4 7.4 0 0 1 15.64 5.56L17.92 3.7A10.2 10.2 0 0 1 20.3 6.08L18.44 8.36A7.4 7.4 0 0 1 19.13 10.02L22.06 10.32A10.2 10.2 0 0 1 22.06 13.68L19.13 13.98A7.4 7.4 0 0 1 18.44 15.64L20.3 17.92A10.2 10.2 0 0 1 17.92 20.3L15.64 18.44A7.4 7.4 0 0 1 13.98 19.13L13.68 22.06A10.2 10.2 0 0 1 10.32 22.06L10.02 19.13A7.4 7.4 0 0 1 8.36 18.44L6.08 20.3A10.2 10.2 0 0 1 3.7 17.92L5.56 15.64A7.4 7.4 0 0 1 4.87 13.98L1.94 13.68A10.2 10.2 0 0 1 1.94 10.32L4.87 10.02A7.4 7.4 0 0 1 5.56 8.36L3.7 6.08A10.2 10.2 0 0 1 6.08 3.7L8.36 5.56A7.4 7.4 0 0 1 10.02 4.87ZM15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0z',
    more: 'M12 5.5h.01M12 12h.01M12 18.5h.01',
    download: 'M12 4v11M7 10.5l5 5 5-5M5 20h14',
    close: 'M6 6l12 12M18 6L6 18',
    image: 'M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4M15.5 9h.01',
    video: 'M4 6h12v12H4zM16 10l4-2.5v9L16 14',
    audio: 'M9 18V6l10-2v12M9 18a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0zM19 16a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0z',
    link: 'M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1',
    note: 'M6 3h9l4 4v14H6zM14 3v5h5M9 12h7M9 16h7',
    file: 'M6 3h9l4 4v14H6zM14 3v5h5',
    pdf: 'M6 3h9l4 4v14H6zM14 3v5h5M9 15h6',
    menu: 'M4 7h16M4 12h16M4 17h16',
    shield: 'M12 3l8 3v6c0 4.5-3.4 8-8 9-4.6-1-8-4.5-8-9V6z',
    galaxy: 'M12 12.01h.01M12 8.5c3 0 5.5 1.6 5.5 3.5S15 15.5 12 15.5M12 15.5c-3 0-5.5-1.6-5.5-3.5M17.5 12c0 3.6-2.5 6.5-5.5 6.5M6.5 12C6.5 8.4 9 5.5 12 5.5M20 12a8 8 0 0 1-8 8M4 12a8 8 0 0 1 8-8',
    sparkles: 'M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8zM19 16l.7 1.8L21.5 18.5l-1.8.7L19 21l-.7-1.8-1.8-.7 1.8-.7z',
    home: 'M4 11l8-7 8 7v9h-5v-6H9v6H4z',
    move: 'M5 12h14M14 7l5 5-5 5',
    trash: 'M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13',
    restore: 'M4 12a8 8 0 1 0 2.3-5.7M4 4v4h4',
    masonry: 'M4 4h7v9H4zM13 4h7v5h-7zM13 11h7v9h-7zM4 15h7v5H4z',
    cards: 'M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z',
    list: 'M4 6h3v3H4zM9 7.5h11M4 15h3v3H4zM9 16.5h11',
    headlines: 'M4 6h16M4 10h16M4 14h16M4 18h16',
    filter: 'M4 5h16l-6 7.5V19l-4 1.5v-8z',
    gif: 'M4 7h16v10H4zM8.5 10.5h-2v3h2v-1M11.5 10.5v3M14.5 13.5v-3h2M14.5 12h1.5',
    sort: 'M7 4v16M4 17l3 3 3-3M13 6h7M13 11h5M13 16h3',
    key: 'M7.5 8.5a3.5 3.5 0 1 1 0 7 3.5 3.5 0 0 1 0-7zM11 12h10M18 12v3M21 12v2',
    plus: 'M12 5v14M5 12h14',
    edit: 'M4 20h4L19 9l-4-4L4 16zM13.5 6.5l4 4',
    refresh: 'M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7',
    undo: 'M9 7L4 12l5 5M4 12h9a6 6 0 0 1 0 8h-3',
    upload: 'M12 20V9M7 13.5l5-5 5 5M5 4h14',
    select: 'M4 4h16v16H4zM8 12l3 3 5-6',
    up: 'M12 19V5M6 11l6-6 6 6',
    back: 'M19 12H5M11 6l-6 6 6 6',
    down: 'M12 5v14M6 13l6 6 6-6',
    check: 'M5 12.5l4.5 4.5L19 7.5',
    star: 'M12 4l2.4 5 5.6.7-4.1 3.8 1.1 5.5L12 16.3 7 19l1.1-5.5L4 9.7 9.6 9z',
    tasks: 'M8 5v14M5 16l3 3 3-3M16 19V5M13 8l3-3 3 3',
    minus: 'M5 12h14',
    fit: 'M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5',
    center: 'M12 3v4M12 17v4M3 12h4M17 12h4M12 12.01h.01',
    play: 'M8 5.5v13l11-6.5z',
    pause: 'M8.5 5v14M15.5 5v14',
    volume: 'M4 9.5h3.5L12 5.5v13l-4.5-4H4zM15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11',
    mute: 'M4 9.5h3.5L12 5.5v13l-4.5-4H4zM16 9.5l5 5M21 9.5l-5 5',
    compare: 'M4 5h7v14H4zM13 5h7v14h-7zM12 3v18',
    chart: 'M5 20V11M12 20V4M19 20v-6',
    expand: 'M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5',
    camera: 'M4 8h3.5l1.5-2h6l1.5 2H20v11H4zM12 11a3 3 0 1 1 0 6 3 3 0 0 1 0-6z',
    fast: 'M4 6l7 6-7 6zM13 6l7 6-7 6z',
    reverse: 'M3 12h18M9 6l-6 6 6 6',
    viewWave: 'M2 12h2.5l2-6 3 12 3-9 2 5 2-2H22',
    viewSpectrum: 'M4 4h5v5H4zM11 4h4v5h-4zM17 4h3v5h-3zM4 11h5v4H4zM11 11h4v4h-4zM4 17h5v3H4zM17 11h3v4h-3z',
    equalizer: 'M6 4v6M6 14v6M12 4v2M12 10v10M18 4v9M18 17v3M4 10h4M10 6h4M16 13h4',
    viewRealWave: 'M2 12h2l1.5-7 2 14 2-12 2 9 1.5-5h2l1.5-5 2 12 1.5-7H22',
    viewLiveWave: 'M4 10v4M8 7v10M12 4v16M16 7v10M20 10v4',
    viewBands: 'M4 20V13M4 20h16M9 20V6M14 20v-9M19 20V9M7 7h4M12 12h4M17 10h4',
    viewLive: 'M12 12.5a1 1 0 1 0 0-1 1 1 0 0 0 0 1zM8 8a5.7 5.7 0 0 0 0 8M16 8a5.7 5.7 0 0 1 0 8M5 5a9.9 9.9 0 0 0 0 14M19 5a9.9 9.9 0 0 1 0 14',
    rewind: 'M20 6l-7 6 7 6zM11 6l-7 6 7 6z',
    frameNext: 'M5 6l9 6-9 6zM19 6v12',
    framePrev: 'M19 6l-9 6 9 6zM5 6v12',
    speed: 'M4 18a8 8 0 1 1 16 0M12 18l4-6M12 8v1M6.5 11l.7.7M17.5 11l-.7.7',
    section: 'M4 12h16M4 7v10M20 7v10',
    toStart: 'M6 5v14M19 5l-9 7 9 7z',
    toEnd: 'M18 5v14M5 5l9 7-9 7z',
    repeat: 'M17 3l3 3-3 3M20 6H8a4 4 0 0 0-4 4v1M7 21l-3-3 3-3M4 18h12a4 4 0 0 0 4-4v-1',
    markStart: 'M7 5v14M7 5h4M7 19h4M12 12h8M17 9l3 3-3 3',
    markEnd: 'M17 5v14M17 5h-4M17 19h-4M12 12H4M7 9l-3 3 3 3',
    follow: 'M5 4v16M5 5h11l-2 3.5 2 3.5H5',
    pin: 'M12 21s-6-5.6-6-10.5a6 6 0 0 1 12 0C18 15.4 12 21 12 21zM12 8.5a2 2 0 1 1 0 4 2 2 0 0 1 0-4z',
    wave: 'M3 12h2l2-6 3 12 3-12 3 12 2-6h3',
    pixels: 'M4 4h4v4H4zM12 4h4v4h-4zM8 8h4v4H8zM16 8h4v4h-4zM4 12h4v4H4zM12 12h4v4h-4zM8 16h4v4H8zM16 16h4v4h-4z',
  } as const;

  export type IconName = keyof typeof PATHS;
</script>

<script lang="ts">
  let { name, size = 18 }: { name: IconName; size?: number } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.7"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  focusable="false"
>
  <path d={PATHS[name]} />
</svg>
