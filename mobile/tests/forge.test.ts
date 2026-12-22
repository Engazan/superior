import { expect, it } from 'vitest';
import { parseForge } from '../src/relay/forge';

it('reads forge items and drops unsafe links and bad rows', () => {
  const list = parseForge({
    repo: 'acme/web',
    more: true,
    items: [
      { id: 7, title: 'Add login', state: 'merged', url: 'https://g/7', author: 'ana', labels: [{ name: 'bug', color: '#d73a4a' }, { name: 'x', color: 'red' }], comments: 2, draft: false, pipeline: 'failed', updatedAt: 10 },
      { id: 8, title: 'Bad link', state: 'open', url: 'javascript:alert(1)', labels: 'no' },
      { id: 9, title: 'Bad state', state: 'gone' },
    ],
  });
  expect(list.repo).toBe('acme/web');
  expect(list.more).toBe(true);
  expect(list.items.map((i) => i.id)).toEqual([7, 8]);
  expect(list.items[0].labels).toEqual([{ name: 'bug', color: '#d73a4a' }, { name: 'x', color: null }]);
  expect(list.items[1].url).toBe('');
  expect(list.items[1].pipeline).toBeNull();
  expect(() => parseForge({ items: [] })).toThrow('invalid_packet');
});
