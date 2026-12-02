import { relativeTime } from './time';

const now = new Date(2026, 11, 2, 15, 30).getTime(); // 2 Dec 2026, 15:30 local

test('today shows HH:MM', () => {
  expect(relativeTime(new Date(2026, 11, 2, 12, 40).getTime(), now)).toBe('12:40');
  expect(relativeTime(new Date(2026, 11, 2, 0, 5).getTime(), now)).toBe('00:05');
});

test('yesterday shows Yesterday', () => {
  expect(relativeTime(new Date(2026, 11, 1, 23, 59).getTime(), now)).toBe('Yesterday');
  expect(relativeTime(new Date(2026, 11, 1, 0, 0).getTime(), now)).toBe('Yesterday');
});

test('older shows day and month', () => {
  expect(relativeTime(new Date(2026, 10, 30, 9, 0).getTime(), now)).toBe('30 Nov');
  expect(relativeTime(new Date(2026, 0, 3).getTime(), now)).toBe('3 Jan');
});
