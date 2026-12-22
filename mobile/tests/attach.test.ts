import { expect, it, vi } from 'vitest';

vi.mock('expo-image-picker', () => ({}));
vi.mock('expo-image-manipulator', () => ({ ImageManipulator: {}, SaveFormat: { JPEG: 'jpeg' } }));

const { base64Parts, fitSize } = await import('../src/terminal/attach');

it('splits base64 into parts that decode alone', () => {
  const data = Buffer.from('hello world, this is an image').toString('base64');
  const parts = base64Parts(data, 8);
  expect(parts.every((p) => p.length <= 8)).toBe(true);
  expect(parts.map((p) => Buffer.from(p, 'base64').toString()).join('')).toBe('hello world, this is an image');
  expect(base64Parts('')).toEqual(['']);
  expect(() => base64Parts(data, 6)).toThrow();
});

it('makes only large images smaller', () => {
  expect(fitSize(1200, 800)).toBeNull();
  expect(fitSize(4032, 3024)).toEqual({ width: 2048 });
  expect(fitSize(3024, 4032)).toEqual({ height: 2048 });
});
