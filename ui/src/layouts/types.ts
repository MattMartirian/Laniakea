/** Dialogs a layout can open. App owns them so every layout shares one copy. */
export interface LayoutProps {
  onOpenSettings: () => void;
  onRevealHidden: () => void;
  onUnlockAll: () => void;
}
