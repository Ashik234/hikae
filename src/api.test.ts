import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, expect, test } from 'vitest';
import { imgUrl, pasteAll, queueStatus, searchItems, setPause, startPasteQueue, stopPasteQueue } from './api';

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

test('queue commands pass ids in pick order', async () => {
  const calls: Array<[string, unknown]> = [];
  mockIPC((cmd, args) => {
    calls.push([cmd, args]);
    return cmd === 'queue_status' ? { active: false, next: 0, total: 0 } : 'pasted';
  });
  await pasteAll([3, 1, 2]);
  await startPasteQueue([3, 1]);
  await stopPasteQueue();
  expect(await queueStatus()).toEqual({ active: false, next: 0, total: 0 });
  expect(calls).toEqual([
    ['paste_all', { ids: [3, 1, 2] }],
    ['start_paste_queue', { ids: [3, 1] }],
    ['stop_paste_queue', {}],
    ['queue_status', {}],
  ]);
});
