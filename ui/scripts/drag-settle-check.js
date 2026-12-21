// Scripted check that a dropped card never snaps: paste into the browser
// console of the mock dev server (`npm run dev`), open a folder with items
// in Mosaico, and run it. It drags a card, drops it fast, and changes the
// layout (card size) while the card is still settling. It reports the
// largest jump of the lifted copy between frames and how far it was from its
// place when it was removed. Both should be small (jump under ~60px per
// frame at speed, last steps shrinking towards 0, no sudden big step).
(async () => {
  const w = (ms) => new Promise((r) => setTimeout(r, ms));
  const { zoom } = await import('/src/lib/state/zoom.svelte.ts');
  const { view } = await import('/src/lib/state/view.svelte.ts');
  view.setSort('manual');
  await w(600);
  const cards = () => [...document.querySelectorAll('.scroller [id^="row-"]')].filter((e) => !e.className.includes('folder'));
  const ev = (t, x, y, el) =>
    (el || window).dispatchEvent(new PointerEvent(t, { bubbles: true, clientX: x, clientY: y, button: 0, pointerType: 'mouse' }));
  const results = [];
  for (const scenario of ['fast drop', 'drop during a layout change']) {
    const list = cards();
    const src = list[0];
    const from = src.getBoundingClientRect();
    ev('pointerdown', from.left + 10, from.top + 10, src);
    const to = list[Math.min(2, list.length - 1)].getBoundingClientRect();
    for (let i = 0; i <= 6; i++) {
      ev('pointermove', from.left + 10 + ((to.left + to.width * 0.8 - from.left - 10) * i) / 6, from.top + 10 + ((to.top + 20 - from.top - 10) * i) / 6);
      await w(16);
    }
    const frames = [];
    const sizes = [];
    let lastSize = null;
    let last = null;
    let running = true;
    const sample = () => {
      const g = document.querySelector('.drag-ghost-card');
      if (g) {
        const r = g.getBoundingClientRect();
        const now = { x: r.left, y: r.top };
        if (last) frames.push(Math.hypot(now.x - last.x, now.y - last.y));
        last = now;
        if (lastSize) sizes.push(Math.abs(r.width - lastSize.w) + Math.abs(r.height - lastSize.h));
        lastSize = { w: r.width, h: r.height };
      }
      if (running) setTimeout(sample, 8);
    };
    ev('pointerup', to.left + to.width * 0.8, to.top + 20);
    sample();
    if (scenario !== 'fast drop') {
      await w(60);
      zoom.set(zoom.factor * 1.4);
    }
    // Wait for the copy to finish; remember where it was in the last frame.
    let guard = 0;
    while (document.querySelector('.drag-ghost-card') && guard++ < 400) await w(10);
    running = false;
    const card = cards().find((c) => c.getAttribute('aria-label') === src.getAttribute('aria-label'));
    results.push({
      scenario,
      ended: !document.querySelector('.drag-ghost-card'),
      maxJump: Math.round(Math.max(0, ...frames)),
      lastSizeSteps: sizes.slice(-4).map((n) => Math.round(n * 10) / 10),
      lastSteps: frames.slice(-4).map((n) => Math.round(n * 10) / 10),
      framesSeen: frames.length,
      stillHidden: document.querySelectorAll('[data-moving]').length,
    });
    zoom.set(0.5);
    await w(600);
  }
  // Zoom while idle: card sizes must be transitions that pass through in-between
  // values. The pane may not tick animations, so step their clock by hand.
  const probe = cards()[0];
  const slot = probe.closest('.slot') || probe.parentElement;
  const widths = [];
  zoom.set(1.5);
  await w(30);
  const running = slot.getAnimations();
  for (let t = 0; t <= 260; t += 20) {
    running.forEach((a) => (a.currentTime = t));
    widths.push(Math.round(slot.getBoundingClientRect().width));
  }
  running.forEach((a) => a.finish());
  let worst = Math.max(...widths.slice(1).map((n, i) => Math.abs(n - widths[i])));
  let worstSize = Math.abs(widths[widths.length - 1] - widths[0]);
  results.push({ scenario: 'zoom while idle', widths, largestStepOfTotal: `${Math.round(worst)} of ${Math.round(worstSize)}` });
  zoom.set(0.5);
  console.table(results);
  return results;
})();
