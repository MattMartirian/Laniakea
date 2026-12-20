<script lang="ts" module>
  // 24x24 stroke icons. Paths are drawn for this project (no icon font, no network).
  const PATHS = {
    folder: 'M3 6.5A1.5 1.5 0 0 1 4.5 5h4.6l2 2h8.4A1.5 1.5 0 0 1 21 8.5v9a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 17.5z',
    lock: 'M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3',
    unlock: 'M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 6.8-1.2',
    hidden: 'M3 12s3.5-6 9-6c1.6 0 3 .5 4.2 1.2M21 12s-3.5 6-9 6c-1.6 0-3-.5-4.2-1.2M4 4l16 16',
    chevron: 'M9 6l6 6-6 6',
    search: 'M11 4a7 7 0 1 1 0 14 7 7 0 0 1 0-14zM16.5 16.5L21 21',
    tag: 'M3 12V4h8l9 9-8 8zM7.5 7.5h.01',
    gear: 'M12 9a3 3 0 1 1 0 6 3 3 0 0 1 0-6zM10.5 3h3l.5 2.5 2 1 2.2-1.4 2.1 2.1-1.4 2.2 1 2 2.6.6v3l-2.6.5-1 2 1.4 2.2-2.1 2.1-2.2-1.4-2 1-.5 2.6h-3l-.5-2.6-2-1-2.2 1.4-2.1-2.1 1.4-2.2-1-2L3 13.5v-3l2.5-.5 1-2-1.4-2.2 2.1-2.1 2.2 1.4 2-1z',
    more: 'M12 5.5h.01M12 12h.01M12 18.5h.01',
    download: 'M12 4v11M7 10.5l5 5 5-5M5 20h14',
    close: 'M6 6l12 12M18 6L6 18',
    image: 'M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4M15.5 9h.01',
    video: 'M4 6h12v12H4zM16 10l4-2.5v9L16 14',
    audio: 'M9 18V6l10-2v12M9 18a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0zM19 16a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0z',
    link: 'M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1',
    note: 'M6 3h9l4 4v14H6zM14 3v5h5M9 12h7M9 16h7',
    pdf: 'M6 3h9l4 4v14H6zM14 3v5h5M9 15h6',
    menu: 'M4 7h16M4 12h16M4 17h16',
    shield: 'M12 3l8 3v6c0 4.5-3.4 8-8 9-4.6-1-8-4.5-8-9V6z',
    home: 'M4 11l8-7 8 7v9h-5v-6H9v6H4z',
    move: 'M5 12h14M14 7l5 5-5 5',
    trash: 'M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13',
    check: 'M5 12.5l4.5 4.5L19 7.5',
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
