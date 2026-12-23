import assert from 'node:assert/strict';
import { test } from 'node:test';
import { easeInOut, hexToOklch, lerpOklch, oklchToHex, parseHex } from './color-lerp.ts';

test('a colour survives the trip to OKLCH and back', () => {
  for (const hex of ['#000000', '#ffffff', '#8f9dff', '#ff4a3d', '#0a0a0c', '#e6b85c', '#3a62a0', '#808080']) {
    const o = hexToOklch(hex);
    assert.ok(o);
    assert.equal(oklchToHex(o), hex);
  }
});

test('only #rrggbb is understood', () => {
  assert.equal(parseHex('red'), null);
  assert.equal(parseHex('#fff'), null);
  assert.equal(hexToOklch('rgb(1,2,3)'), null);
});

test('the ends of a blend are the exact colours', () => {
  const a = hexToOklch('#111318')!;
  const b = hexToOklch('#f5f6f9')!;
  assert.equal(oklchToHex(lerpOklch(a, b, 0)), '#111318');
  assert.equal(oklchToHex(lerpOklch(a, b, 1)), '#f5f6f9');
});

test('the hue goes the short way round', () => {
  const red = { l: 0.6, c: 0.2, h: 350 };
  const orange = { l: 0.6, c: 0.2, h: 20 };
  assert.ok(Math.abs(lerpOklch(red, orange, 0.5).h - 5) < 1e-9);
  assert.ok(Math.abs(lerpOklch(orange, red, 0.5).h - 5) < 1e-9);
  const blue = { l: 0.6, c: 0.2, h: 260 };
  const yellow = { l: 0.6, c: 0.2, h: 100 };
  assert.ok(Math.abs(lerpOklch(blue, yellow, 0.5).h - 180) < 1e-9);
});

test('a grey end takes the other end\'s hue instead of sweeping through the wheel', () => {
  const grey = hexToOklch('#808080')!;
  const teal = hexToOklch('#0b7680')!;
  assert.equal(grey.c, 0);
  const mid = lerpOklch(grey, teal, 0.5);
  assert.ok(Math.abs(mid.h - teal.h) < 1e-9);
  assert.ok(mid.c > 0 && mid.c < teal.c);
  assert.deepEqual(lerpOklch(grey, hexToOklch('#ffffff')!, 0.5).h, 0);
});

test('blending two vivid colours does not go grey in the middle, unlike RGB', () => {
  const a = hexToOklch('#0055ff')!;
  const b = hexToOklch('#ffaa00')!;
  const mid = lerpOklch(a, b, 0.5);
  const rgbMid = hexToOklch('#808080')!; // what a straight RGB average of those two is near
  assert.ok(mid.c > 0.1);
  assert.ok(mid.c > rgbMid.c + 0.1);
});

test('a colour outside sRGB is pulled in to something valid, keeping its lightness', () => {
  const hex = oklchToHex({ l: 0.7, c: 0.5, h: 150 });
  assert.match(hex, /^#[0-9a-f]{6}$/);
  assert.ok(Math.abs(hexToOklch(hex)!.l - 0.7) < 0.02);
  assert.equal(oklchToHex({ l: 1.4, c: 0.1, h: 10 }), '#ffffff');
  assert.equal(oklchToHex({ l: -0.2, c: 0.1, h: 10 }), '#000000');
});

test('the easing starts at 0, ends at 1 and rises in between', () => {
  assert.equal(easeInOut(0), 0);
  assert.equal(easeInOut(1), 1);
  assert.ok(easeInOut(0.25) < 0.25 && easeInOut(0.75) > 0.75);
  assert.equal(easeInOut(0.5), 0.5);
});
