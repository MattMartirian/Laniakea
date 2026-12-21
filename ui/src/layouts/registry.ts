/** Every screen layout the Test switcher can show, in menu order. */
import type { Component } from 'svelte';
import ClassicLayout from './classic/ClassicLayout.svelte';
import CommandLayout from './command/CommandLayout.svelte';
import InspectorLayout from './inspector/InspectorLayout.svelte';
import ShelfLayout from './shelf/ShelfLayout.svelte';
import TagsLayout from './tags/TagsLayout.svelte';
import V2Layout from './v2/V2Layout.svelte';
import WallLayout from './wall/WallLayout.svelte';
import type { LayoutProps } from './types';
import type { LayoutId } from '../lib/state/layout.svelte';

export const LAYOUTS: Record<LayoutId, Component<LayoutProps>> = {
  classic: ClassicLayout,
  v2: V2Layout,
  shelf: ShelfLayout,
  command: CommandLayout,
  inspector: InspectorLayout,
  tags: TagsLayout,
  wall: WallLayout,
};
