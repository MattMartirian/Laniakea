<script lang="ts">
  import './styles/tokens.css';
  import './styles/base.css';
  import HiddenDialog from './components/HiddenDialog.svelte';
  import MainLayout from './components/MainLayout.svelte';
  import { fadeToTheme } from './lib/theme-fade';
  import { allThemes } from './lib/themes';
  import { onZonesLocked, setWindowIcon } from './lib/native';
  import SettingsDialog from './components/SettingsDialog.svelte';
  import TagManager from './components/TagManager.svelte';
  import BulkTagPanel from './components/BulkTagPanel.svelte';
  import ThemeBuilder from './components/ThemeBuilder.svelte';
  import PrivacyCover from './components/PrivacyCover.svelte';
  import Toasts from './components/Toasts.svelte';
  import ContextMenu from './components/ContextMenu.svelte';
  import DeleteDialog from './components/DeleteDialog.svelte';
  import DragOutDialog from './components/DragOutDialog.svelte';
  import VaultDialog from './components/VaultDialog.svelte';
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
  import { listenForStartPreview } from './lib/devtools/start-preview';
  import { listenForWizardPreview, wizardPreview } from './lib/devtools/wizard-preview.svelte';
  import { api } from './lib/api';
  import { contextMenu, wantsNativeMenu } from './lib/state/contextmenu.svelte';
  import { i18n, t } from './lib/i18n/index.svelte';
  import { applyMotionToDocument, motion } from './lib/motion/index.svelte';
  import { mFade } from './lib/motion/transitions';
  import { leaveStartScreen, rememberStartColors, startScreenSeen } from './lib/start-screen';
  import { library } from './lib/state/library.svelte';
  import { guardOf } from './lib/zones';
  import { selection } from './lib/state/selection.svelte';
  import { settings } from './lib/state/settings.svelte';
  import { tellCutTransfers } from './lib/state/cut-transfers';
  import { watchIdle } from './lib/state/autolock.svelte';
  import { backup } from './lib/state/backup.svelte';
  import { view } from './lib/state/view.svelte';
  import { viewer } from './lib/state/viewer.svelte';

  if (DEVTOOLS) {
    listenForWizardPreview();
    listenForStartPreview();
  }

  let hiddenDialog = $state<HiddenDialog>();
  let settingsDialog = $state<SettingsDialog>();
  let masterDialog = $state<MasterDialog>();

  /** Loading the status, asking where the library goes, or showing it. */
  let phase = $state<'loading' | 'setup' | 'ready'>('loading');
  let suggested = $state('');
  let portable = $state(false);
  /** Where the library was, when it is not there any more. */
  let lost = $state('');

  // The zones lock themselves after the idle time the user chose, while the app is showing the library.
  $effect(() => {
    if (phase !== 'ready') return;
    void settings.autoLockMinutes;
    return watchIdle();
  });

  // They also lock when the computer sleeps or its screen locks, or when the service saw no activity: what was on screen goes with them.
  $effect(() => {
    const listening = onZonesLocked(() => void library.lockAll());
    return () => void listening.then((stop) => stop());
  });

  async function start(): Promise<void> {
    await Promise.all([library.refresh(), view.load(), startScreenSeen()]);
    phase = 'ready';
    void deletePolicy.load().catch(() => undefined);
    void tagSync.load().catch(() => undefined);
    void backup.load();
    void tellCutTransfers();
    // Files added or removed in the Explorer show up once the scan ends.
    api.scan().then(() => library.refresh(), () => {});
  }

  api.status().then(
    async (status) => {
      suggested = status.defaultLibrary;
      portable = status.portable ?? false;
      lost = status.lost ?? '';
      if (status.library && status.setUp) void start();
      else {
        await startScreenSeen();
        phase = 'setup';
      }
    },
    () => (phase = 'setup'),
  );

  // The start screen stays until there is something to show in its place.
  $effect(() => {
    if (phase !== 'loading') leaveStartScreen();
  });

  $effect(() => {
    void motion.level;
    applyMotionToDocument();
  });

  $effect(() => {
    fadeToTheme(settings.theme);
    document.documentElement.lang = i18n.locale;
  });

  // The window's icon wears the theme's colours, and so will the next start screen.
  $effect(() => {
    const info = allThemes().find((x) => x.id === settings.theme);
    if (!info) return;
    void setWindowIcon(info.swatch[0], info.swatch[2]);
    rememberStartColors(info.swatch[0], info.swatch[2], info.scheme);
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
    if (event.target instanceof Element && event.target.closest('dialog')) return;
    contextMenu.open(event.clientX, event.clientY, 'background', {
      zone: library.current ? guardOf(library.current) : 'public',
      refresh: () => void library.refresh(),
    });
  }

  /**
   * The browser never drags anything out by itself: a picture of a protected zone would land readable on the disk
   * with no warning. The app has its own way (`dragOut`).
   */
  function onDragStart(event: DragEvent): void {
    if (!(event.target instanceof Element && event.target.closest('input, textarea'))) event.preventDefault();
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

<svelte:window onkeydown={onKeydown} oncontextmenu={onContextMenu} ondragstart={onDragStart} onkeydowncapture={escapeBack} />

<a class="skip" href="#main">{t('app.skip')}</a>

{#if phase === 'setup'}
  <Wizard {suggested} {lost} {portable} onClose={() => void start()} />
{:else if phase === 'ready'}
  <!-- The whole app fades in once the library is ready, instead of appearing in one frame. -->
  <div class="app-root" in:mFade={{ kind: 'view' }}>
    <MainLayout
      onOpenSettings={() => settingsDialog?.open()}
      onRevealHidden={() => hiddenDialog?.open()}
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
<DragOutDialog />
<VaultDialog />
<TrashDialog />
{#if phase === 'ready'}<TagSyncDialog />{/if}
<ContextMenu />
<JobsWidget />
<Toasts />
{#if phase === 'ready'}
  <PrivacyCover />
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
