<script lang="ts">
  import './styles/tokens.css';
  import './styles/base.css';
  import HiddenDialog from './components/HiddenDialog.svelte';
  import LayoutSwitcher from './components/LayoutSwitcher.svelte';
  import SettingsDialog from './components/SettingsDialog.svelte';
  import Toasts from './components/Toasts.svelte';
  import ContextMenu from './components/ContextMenu.svelte';
  import MasterDialog from './components/MasterDialog.svelte';
  import { contextMenu, wantsNativeMenu } from './lib/state/contextmenu.svelte';
  import { i18n, t } from './lib/i18n/index.svelte';
  import { applyMotionToDocument, motion } from './lib/motion/index.svelte';
  import { library } from './lib/state/library.svelte';
  import { settings } from './lib/state/settings.svelte';
  import { layout, type LayoutId } from './lib/state/layout.svelte';
  import { LAYOUTS } from './layouts/registry';

  let hiddenDialog = $state<HiddenDialog>();
  let settingsDialog = $state<SettingsDialog>();
  let masterDialog = $state<MasterDialog>();

  const available = Object.keys(LAYOUTS) as LayoutId[];
  const Layout = $derived(LAYOUTS[layout.id] ?? LAYOUTS.classic!);

  void library.refresh();

  $effect(() => {
    void motion.level;
    applyMotionToDocument();
  });

  $effect(() => {
    document.documentElement.dataset.theme = settings.theme;
    document.documentElement.lang = i18n.locale;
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

  function onKeydown(event: KeyboardEvent): void {
    // Panic shortcut (ARQ-06): locks every protected zone of this session.
    if (event.ctrlKey && event.shiftKey && event.key.toLowerCase() === 'l') {
      event.preventDefault();
      void library.lockAll();
    } else if (event.key === '/' && !isTyping(event.target)) {
      event.preventDefault();
      document.getElementById('search-input')?.focus();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} oncontextmenu={onContextMenu} />

<a class="skip" href="#main">{t('app.skip')}</a>

<Layout
  onOpenSettings={() => settingsDialog?.open()}
  onRevealHidden={() => hiddenDialog?.open()}
  onUnlockAll={() => masterDialog?.open()}
/>

<HiddenDialog bind:this={hiddenDialog} />
<SettingsDialog bind:this={settingsDialog} />
<MasterDialog bind:this={masterDialog} onOpenSettings={() => settingsDialog?.open()} />
<ContextMenu />
<Toasts />
<LayoutSwitcher {available} />

<style>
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
