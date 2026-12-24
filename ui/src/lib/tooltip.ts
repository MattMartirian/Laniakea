/**
 * A small tooltip that shows at once, on hover and on keyboard focus. It lives on <body>, above everything, so no
 * card or list can clip it, and it is placed by `placeTip`: below its anchor, so it never covers the thing the
 * anchor belongs to, flipped above only when there is no room below, and kept inside the window. Use it as `{@attach tip(text)}` on an element; the element also needs its own
 * aria-label, because the tooltip is only for the eye.
 */

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Where a tooltip of size `tip` goes for an `anchor`, inside a window of `view`. Pure, so it can be tested. */
export function placeTip(anchor: Box, tip: { w: number; h: number }, view: { w: number; h: number }, gap = 6, edge = 4): { x: number; y: number; below: boolean } {
  const below = anchor.y + anchor.h + gap + tip.h <= view.h - edge;
  const y = below ? anchor.y + anchor.h + gap : anchor.y - tip.h - gap;
  const centred = anchor.x + anchor.w / 2 - tip.w / 2;
  const x = Math.max(edge, Math.min(centred, view.w - tip.w - edge));
  return { x, y: Math.max(edge, Math.min(y, view.h - tip.h - edge)), below };
}

/** An attachment that gives its element a tooltip with `text`, after `delayMs` (none by default). */
export function tip(text: string, delayMs = 0): (el: HTMLElement) => () => void {
  return (el) => {
    let bubble: HTMLElement | null = null;
    let timer = 0;
    const hide = (): void => {
      clearTimeout(timer);
      bubble?.remove();
      bubble = null;
    };
    const show = (): void => {
      hide();
      if (delayMs > 0) timer = window.setTimeout(place, delayMs);
      else place();
    };
    const place = (): void => {
      bubble = document.createElement('div');
      bubble.className = 'tip';
      bubble.setAttribute('aria-hidden', 'true');
      bubble.textContent = text;
      document.body.append(bubble);
      const a = el.getBoundingClientRect();
      const b = bubble.getBoundingClientRect();
      const p = placeTip({ x: a.x, y: a.y, w: a.width, h: a.height }, { w: b.width, h: b.height }, { w: innerWidth, h: innerHeight });
      bubble.style.left = `${p.x}px`;
      bubble.style.top = `${p.y}px`;
      bubble.classList.add('on');
    };
    el.addEventListener('pointerenter', show);
    el.addEventListener('pointerleave', hide);
    // A tooltip that waits is for icon-only buttons: a click or a menu moving the focus must not raise it, only the keyboard.
    const onFocus = (): void => {
      if (delayMs === 0 || el.matches(':focus-visible')) show();
    };
    el.addEventListener('focus', onFocus);
    el.addEventListener('blur', hide);
    addEventListener('scroll', hide, true);
    return () => {
      hide();
      el.removeEventListener('pointerenter', show);
      el.removeEventListener('pointerleave', hide);
      el.removeEventListener('focus', onFocus);
      el.removeEventListener('blur', hide);
      removeEventListener('scroll', hide, true);
    };
  };
}
