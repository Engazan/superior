import { expect, it } from 'vitest';
import { fitFontSize, MAX_FONT, MIN_FONT, packetSize } from '../src/terminal/fit';

it('fits the columns in the width, in half pixel steps', () => {
  // 80 columns of 0.6 px per 1 px of font in 375 px: 375 / 48 = 7.8 → 7.5.
  expect(fitFontSize(375, 80, 0.6)).toBe(7.5);
  expect(fitFontSize(375, 40, 0.6)).toBe(15.5);
});

it('keeps the font between the limits', () => {
  expect(fitFontSize(375, 10, 0.6)).toBe(MAX_FONT);
  expect(fitFontSize(375, 400, 0.6)).toBe(MIN_FONT);
  expect(fitFontSize(0, 80, 0.6)).toBe(13);
});

it('reads the size of a screen only when it is valid', () => {
  expect(packetSize({ cols: 120, rows: 40 })).toEqual({ cols: 120, rows: 40 });
  expect(packetSize({ cols: 0, rows: 40 })).toBeNull();
  expect(packetSize({ cols: '120', rows: 40 })).toBeNull();
  expect(packetSize({})).toBeNull();
});
