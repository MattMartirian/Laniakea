<script lang="ts">
  import './styles/tokens.css';
  import './styles/base.css';
  import HiddenDialog from './components/HiddenDialog.svelte';
  import LayoutSwitcher from './components/LayoutSwitcher.svelte';
  import { fadeToTheme } from './lib/theme-fade';
  import { allThemes } from './lib/themes';
  import { setWindowIcon } from './lib/native';
  import SettingsDialog from './components/SettingsDialog.svelte';
  import TagManager from './components/TagManager.svelte';
  import BulkTagPanel from './components/BulkTagPanel.svelte';
  import ThemeBuilder from './components/ThemeBuilder.svelte';
  import Toasts from './components/Toasts.svelte';
  import ContextMenu from './components/ContextMenu.svelte';
  import DeleteDialog from './components/DeleteDialog.svelte';
  import TrashDialog from './components/TrashDialog.svelte';
  import TagSyncDialog from './components/TagSyncDialog.svelte';
  import { tagSync } from './lib/state/tagsync.svelte';
  import { deletePolicy } from './lib/state/deletepolicy.svelte';
  import DropOverlay from './components/DropOverlay.svelte';
  import JobsWidget from './components/JobsWidget.svelte';
  import MasterDialog from './components/MasterDialog.svelte';
  import ImportDialog from './components/ImportDialog.svelte';
  import MoveDialog from './components/MoveDialog.svelte';
  import NameDialog from './components/NameDialog.svelte';
  import Viewer from './components/Viewer.svelte';
  import Wizard from './components/wizard/Wizard.svelte';
  import { DEVTOOLS } from './lib/devtools';
  import { listenForWizardPreview, wizardPreview } from './lib/devtools/wizard-preview.svelte';
  import { api } from './lib/api';
  import { contextMenu, wantsNativeMenu } from './lib/state/contextmenu.svelte';
  import { i18n, t } from './lib/i18n/index.svelte';
  import { applyMotionToDocument, motion } from './lib/motion/index.svelte';
  import { mFade } from './lib/motion/transitions';
  import { library } from './lib/state/library.svelte';
  import { selection } from './lib/state/selection.svelte';
  import { settings } from './lib/state/settings.svelte';
  import { layout, type LayoutId } from './lib/state/layout.svelte';
  import { watchIdle } from './lib/state/autolock.svelte';
  import { view } from './lib/state/view.svelte';
  import { viewer } from './lib/state/viewer.svelte';
  import { LAYOUTS } from './layouts/registry';

  if (DEVTOOLS) listenForWizardPreview();

  let hiddenDialog = $state<HiddenDialog>();
  let settingsDialog = $state<SettingsDialog>();
  let masterDialog = $state<MasterDialog>();

  const available = Object.keys(LAYOUTS) as LayoutId[];
  const Layout = $derived(LAYOUTS[layout.id]);

  /** Loading the status, asking where the library goes, or showing it. */
  let phase = $state<'loading' | 'setup' | 'ready'>('loading');
  let suggested = $state('');

  // The zones lock themselves after the idle time the user chose, while the app is showing the library.
  $effect(() => {
    if (phase !== 'ready') return;
    void settings.autoLockMinutes;
    return watchIdle();
  });

  async function start(): Promise<void> {
    await Promise.all([library.refresh(), view.load()]);
    phase = 'ready';
    void deletePolicy.load().catch(() => undefined);
    void tagSync.load().catch(() => undefined);
    // Files added or removed in the Explorer show up once the scan ends.
    api.scan().then(() => library.refresh(), () => {});
  }

  api.status().then(
    (status) => {
      suggested = status.defaultLibrary;
      if (status.library && status.setUp) void start();
      else phase = 'setup';
    },
    () => (phase = 'setup'),
  );

  $effect(() => {
    void motion.level;
    applyMotionToDocument();
  });

  $effect(() => {
    fadeToTheme(settings.theme);
    document.documentElement.lang = i18n.locale;
  });

  // The window's icon wears the theme's colours.
  $effect(() => {
    const info = allThemes().find((x) => x.id === settings.theme);
    if (info) void setWindowIcon(info.swatch[0], info.swatch[2]);
  });

  function isTyping(target: EventTarget | null): boolean {
    return target instanceof HTMLElement && target.closest('input, textarea, select') !== null;
  }

  /**
   * Replaces the browser menu everywhere except text fields and dialogs,
   * where copy, paste and spelling must keep working.
   */
  function onContextMenu(event: MouseEvent): void {
    if (event.defaultPrevented || wantsNativeMenu(event.target)) return;
    event.preventDefault();
    contextMenu.open(event.clientX, event.clientY, 'background', {
      zone: library.current?.zone ?? 'public',
      refresh: () => void library.refresh(),
    });
  }

  /**
   * Escape, when nothing else wants it, goes back a folder. This runs before the other handlers, so it only acts
   * where nothing is open that Escape would close: a dialog or the viewer, a menu, a text field, a selection.
   */
  function escapeBack(event: KeyboardEvent): void {
    if (event.key !== 'Escape' || event.defaultPrevented || phase !== 'ready' || library.home) return;
    if (isTyping(event.target) || contextMenu.current || selection.size > 0) return;
    if (document.querySelector('dialog[open], [role="dialog"], [role="menu"], [aria-haspopup][aria-expanded="true"], input[aria-expanded="true"]')) return;
    if (library.goBack()) event.preventDefault();
  }

  function onKeydown(event: KeyboardEvent): void {
    // Panic shortcut (ARQ-06): locks every protected zone of this session.
    if (event.ctrlKey && event.shiftKey && event.key.toLowerCase() === 'l') {
      event.preventDefault();
      void library.lockAll();
    } else if (event.key === '/' && !isTyping(event.target)) {
      event.preventDefault();
      // A layout that folds the search into a button opens its panel on this event.
      window.dispatchEvent(new CustomEvent('laniakea:search'));
      requestAnimationFrame(() => document.getElementById('search-input')?.focus());
    }
  }
</script>

<svelte:window onkeydown={onKeydown} oncontextmenu={onContextMenu} onkeydowncapture={escapeBack} />

<a class="skip" href="#main">{t('app.skip')}</a>

{#if phase === 'setup'}
  <Wizard {suggested} onClose={() => void start()} />
{:else if phase === 'ready'}
  <!-- The whole app fades in once the library is ready, instead of appearing in one frame. -->
  <div class="app-root" in:mFade={{ kind: 'view' }}>
    <Layout
      onOpenSettings={() => settingsDialog?.open()}
      onRevealHidden={() => hiddenDialog?.open()}
      onUnlockAll={() => masterDialog?.open()}
    />
  </div>
{/if}

{#if DEVTOOLS && wizardPreview.open && phase !== 'setup'}
  <Wizard preview onClose={() => (wizardPreview.open = false)} />
{/if}

{#if viewer.index !== null}
  <Viewer
    bind:index={() => viewer.index ?? 0, (value) => (viewer.index = value)}
    onClose={() => (viewer.index = null)}
  />
{/if}

<HiddenDialog bind:this={hiddenDialog} />
<SettingsDialog bind:this={settingsDialog} onUnlockAll={() => masterDialog?.open()} />
<MasterDialog bind:this={masterDialog} />
<NameDialog />
<TagManager />
<BulkTagPanel />
<ThemeBuilder />
<ImportDialog />
<MoveDialog />
<DeleteDialog />
<TrashDialog />
{#if phase === 'ready'}<TagSyncDialog />{/if}
<ContextMenu />
<JobsWidget />
<Toasts />
{#if phase === 'ready'}
  <LayoutSwitcher {available} />
  <DropOverlay />
{/if}

<style>
  .app-root {
    height: 100%;
  }
  .skip {
    position: absolute;
    left: 8px;
    top: -40px;
    z-index: 100;
    padding: 6px 10px;
    background: var(--accent);
    color: var(--accent-text);
    border-radius: var(--radius-s);
  }
  .skip:focus {
    top: 8px;
  }
</style>
