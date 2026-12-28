/*
 * Runs before the app has loaded: dresses the start screen (index.html) in the colours of the theme in use, makes the
 * window's buttons work and only then shows the window, which the desktop app opens hidden. Plain script, no imports,
 * and a file of its own because the page's security policy refuses inline ones.
 */
(() => {
  const root = document.documentElement;
  const native = window.__TAURI_INTERNALS__;
  const read = (key) => {
    try {
      return localStorage.getItem(key);
    } catch {
      return null;
    }
  };

  // Written by lib/start-screen.ts each time the theme changes.
  let colors = null;
  try {
    colors = JSON.parse(read('laniakea.start') ?? 'null');
  } catch {
    // The default colours do.
  }
  const hex = (value) => (/^#[0-9a-f]{6}$/i.test(value) ? value : null);
  const background = hex(colors?.background);
  if (background && hex(colors.accent)) {
    root.style.setProperty('--start-bg', background);
    root.style.setProperty('--start-accent', colors.accent);
    root.style.setProperty('--start-text', colors.scheme === 'light' ? '#20242e' : '#e8eaf0');
  }

  // The same choice as lib/motion: the user's, or the system's.
  const motion = read('laniakea.motion');
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  root.dataset.motion = ['full', 'reduced', 'none'].includes(motion) ? motion : still ? 'reduced' : 'full';

  const locale = read('laniakea.locale') ?? navigator.language;
  const spanish = locale.toLowerCase().startsWith('es');
  const texts = spanish
    ? { minimize: 'Minimizar', toggle_maximize: 'Maximizar', close: 'Cerrar', note: 'Preparando tu biblioteca…' }
    : { minimize: 'Minimize', toggle_maximize: 'Maximize', close: 'Close', note: 'Getting your library ready…' };
  root.lang = spanish ? 'es' : 'en';
  document.querySelector('#start .note').textContent = texts.note;

  const ask = (command, args = {}) => native?.invoke(command, { label: 'main', ...args }).catch(() => {});
  for (const button of document.querySelectorAll('#start [data-window]')) {
    const action = button.dataset.window;
    button.setAttribute('aria-label', texts[action]);
    button.addEventListener('click', () => ask(`plugin:window|${action}`));
  }
  // The animation begins here, and so does the time it has been seen for (lib/start-screen.ts).
  const seen = () => {
    document.getElementById('start').classList.add('seen');
    performance.mark('start-seen');
  };
  if (!native) {
    seen();
    return;
  }
  root.classList.add('in-window');
  const painted = background
    ? [ask('plugin:window|set_background_color', { value: background }), ask('plugin:webview|set_webview_background_color', { value: background })]
    : [];
  void Promise.all(painted).then(() => ask('plugin:window|show')).then(seen);
})();
