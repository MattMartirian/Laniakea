/**
 * DEVTOOL: opens the first-run wizard on demand, with Ctrl + Alt + W, so its look can be judged without a fresh
 * library. The wizard is visual only for now: nothing it shows is saved or sent. Esc closes the preview.
 */
import { DEVTOOLS } from './index';

class WizardPreview {
  open = $state(false);
}

export const wizardPreview = new WizardPreview();

let listening = false;

/** Installs the shortcut; safe to call more than once. */
export function listenForWizardPreview(): void {
  if (!DEVTOOLS || listening) return;
  listening = true;
  window.addEventListener('keydown', (e) => {
    if (!(e.ctrlKey && e.altKey && e.key.toLowerCase() === 'w')) return;
    wizardPreview.open = !wizardPreview.open;
    e.preventDefault();
  });
}
