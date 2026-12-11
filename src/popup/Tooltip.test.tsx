import { act, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import Tooltip, { TOOLTIP_DELAY_MS } from './Tooltip';

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
});

function setup(keys?: string[]) {
  render(
    <Tooltip label="Settings" keys={keys}>
      <button type="button" aria-label="Settings">
        x
      </button>
    </Tooltip>,
  );
  return screen.getByRole('button', { name: 'Settings' });
}

test('tooltip_shows_after_the_hover_delay', () => {
  const btn = setup();
  fireEvent.mouseEnter(btn);
  act(() => vi.advanceTimersByTime(TOOLTIP_DELAY_MS - 1));
  expect(screen.queryByRole('tooltip')).not.toBeInTheDocument();
  act(() => vi.advanceTimersByTime(1));
  const tip = screen.getByRole('tooltip');
  expect(tip).toHaveTextContent('Settings');
  expect(btn).toHaveAttribute('aria-describedby', tip.id);
  expect(btn).not.toHaveAttribute('title');
});

test('tooltip_shows_shortcut_keys_as_keycaps', () => {
  const btn = setup(['Ctrl', ',']);
  fireEvent.mouseEnter(btn);
  act(() => vi.advanceTimersByTime(TOOLTIP_DELAY_MS));
  const keys = Array.from(screen.getByRole('tooltip').querySelectorAll('kbd')).map((k) => k.textContent);
  expect(keys).toEqual(['Ctrl', ',']);
});

test('tooltip_hides_on_leave_and_on_press', () => {
  const btn = setup();
  fireEvent.mouseEnter(btn);
  act(() => vi.advanceTimersByTime(TOOLTIP_DELAY_MS));
  fireEvent.mouseLeave(btn);
  expect(screen.queryByRole('tooltip')).not.toBeInTheDocument();
  expect(btn).not.toHaveAttribute('aria-describedby');

  fireEvent.mouseEnter(btn);
  act(() => vi.advanceTimersByTime(TOOLTIP_DELAY_MS));
  fireEvent.mouseDown(btn);
  expect(screen.queryByRole('tooltip')).not.toBeInTheDocument();
});

test('leaving_before_the_delay_never_shows_it', () => {
  const btn = setup();
  fireEvent.mouseEnter(btn);
  act(() => vi.advanceTimersByTime(TOOLTIP_DELAY_MS / 2));
  fireEvent.mouseLeave(btn);
  act(() => vi.advanceTimersByTime(TOOLTIP_DELAY_MS * 2));
  expect(screen.queryByRole('tooltip')).not.toBeInTheDocument();
});

test('child_handlers_still_run', () => {
  const onMouseDown = vi.fn();
  render(
    <Tooltip label="Combine">
      <button type="button" onMouseDown={onMouseDown}>
        Combine
      </button>
    </Tooltip>,
  );
  fireEvent.mouseDown(screen.getByRole('button', { name: 'Combine' }));
  expect(onMouseDown).toHaveBeenCalledOnce();
});
