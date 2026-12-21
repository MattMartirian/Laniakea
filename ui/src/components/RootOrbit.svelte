<script lang="ts">
  /**
   * The root when only folders are shown: its zones as round buttons that
   * circle a point in the middle of the screen, slowly. A click opens the
   * zone; each one is also a drop target and has the folder menu.
   */
  import { onMount } from 'svelte';
  import Icon from './Icon.svelte';
  import type { FolderNode } from '../lib/api/types';
  import { formatCount } from '../lib/format';
  import { t } from '../lib/i18n/index.svelte';
  import { motion } from '../lib/motion/index.svelte';

  let {
    folders,
    onOpen,
    onContext,
  }: {
    folders: FolderNode[];
    onOpen: (folder: FolderNode) => void;
    onContext: (event: MouseEvent, folder: FolderNode) => void;
  } = $props();

  /** Seconds for one turn: slow, but you can tell it moves. */
  const TURN = 70;
  const SIZE = 104;

  let width = $state(0);
  let height = $state(0);
  let angle = $state(-Math.PI / 2);
  let paused = false;
  let speed = 1;

  const moving = $derived(motion.allowsMovement);
  const radius = $derived(Math.max(0, Math.min(width / 2 - SIZE, height / 2 - SIZE * 0.9)));
  const single = $derived(folders.length === 1);

  function placeOf(index: number): { x: number; y: number } {
    if (single) return { x: 0, y: 0 };
    const a = angle + (index / folders.length) * Math.PI * 2;
    return { x: Math.cos(a) * radius, y: Math.sin(a) * radius };
  }

  onMount(() => {
    let frame = 0;
    let last = performance.now();
    const step = (now: number) => {
      const dt = Math.min(0.05, (now - last) / 1000);
      last = now;
      // Slows to a stop under the pointer and picks up again, never abruptly.
      speed += ((paused || !moving ? 0 : 1) - speed) * Math.min(1, dt * 5);
      if (speed > 0.001) angle += ((Math.PI * 2) / TURN) * dt * speed;
      frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  });

  function describe(folder: FolderNode): string {
    if (folder.locked || folder.count === undefined) return t('tree.locked');
    if (folder.count > 0) return t('orbit.items', { count: formatCount(folder.count) });
    // A zone whose files all sit in subfolders: say how many folders it holds.
    return folder.children.length > 0
      ? t('orbit.folders', { count: formatCount(folder.children.length) })
      : t('orbit.empty');
  }
  const label = (folder: FolderNode) => (folder.zoneRoot ? t(`zone.${folder.zone}`) : folder.name);
  const icon = (folder: FolderNode) =>
    folder.locked ? 'lock' : folder.zone === 'hidden' ? 'hidden' : 'folder';
</script>

<div
  class="sky"
  bind:clientWidth={width}
  bind:clientHeight={height}
  role="group"
  aria-label={t('list.label')}
>
  {#if !single && radius > 0}
    <span class="path" style:width={`${radius * 2}px`} style:height={`${radius * 2}px`}></span>
  {/if}
  {#each folders as folder, index (folder.id)}
    <button
      type="button"
      class={['body', { locked: folder.locked }]}
      style:transform={`translate(${placeOf(index).x}px, ${placeOf(index).y}px)`}
      data-drop-folder={folder.zone === 'public' && !folder.locked ? folder.id : undefined}
      onclick={() => onOpen(folder)}
      oncontextmenu={(e) => onContext(e, folder)}
      onpointerenter={() => (paused = true)}
      onpointerleave={() => (paused = false)}
      onfocus={() => (paused = true)}
      onblur={() => (paused = false)}
    >
      <span class="disc"><Icon name={icon(folder)} size={36} /></span>
      <span class="name">{label(folder)}</span>
      <span class="hint">{describe(folder)}</span>
    </button>
  {/each}
</div>

<style>
  .sky {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }
  .path {
    position: absolute;
    left: 50%;
    top: 50%;
    translate: -50% -50%;
    border: 1px dashed var(--border);
    border-radius: 50%;
    pointer-events: none;
  }
  .body {
    position: absolute;
    left: 50%;
    top: 50%;
    width: 150px;
    margin: -60px 0 0 -75px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 0;
    background: none;
    border: 0;
    color: var(--text);
    cursor: pointer;
    will-change: transform;
  }
  .disc {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 104px;
    height: 104px;
    border-radius: 50%;
    background: var(--surface-1);
    border: 1px solid var(--border);
    color: var(--accent);
    transition:
      background-color var(--m-micro) ease-out,
      border-color var(--m-micro) ease-out;
  }
  .locked .disc {
    color: var(--text-3);
  }
  .body:hover .disc,
  .body:focus-visible .disc {
    background: var(--surface-2);
    border-color: var(--accent);
  }
  .body:focus-visible {
    outline: none;
  }
  .name {
    margin-top: 6px;
    font-weight: 600;
  }
  .hint {
    font-size: 12px;
    color: var(--text-3);
  }
</style>
