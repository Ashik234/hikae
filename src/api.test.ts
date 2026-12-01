import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, expect, test } from 'vitest';
import { imgUrl, searchItems, setPause } from './api';

afterEach(() => clearMocks());

test('searchItems invokes search_items with camelCase args', async () => {
  const calls: Array<[string, unknown]> = [];
  mockIPC((cmd, args) => {
    calls.push([cmd, args]);
    return [];
  });
  await searchItems('a', 'all', null);
  expect(calls).toEqual([['search_items', { query: 'a', filter: 'all', boardId: null }]]);
});

test('setPause passes minutes through', async () => {
  const calls: Array<[string, unknown]> = [];
  mockIPC((cmd, args) => {
    calls.push([cmd, args]);
  });
  await setPause(null);
  expect(calls).toEqual([['set_pause', { minutes: null }]]);
});

test('imgUrl builds the Windows protocol URL', () => {
  expect(imgUrl('thumb', 5)).toBe('http://img.localhost/thumb/5');
});
