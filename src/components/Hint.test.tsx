import { act, fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import Hint, { HINT_DELAY_MS } from './Hint';
import { TooltipProvider } from '@/components/ui/tooltip';

afterEach(() => {
  vi.useRealTimers();
});

test('shows_label_and_keycaps_on_hover', async () => {
  const user = userEvent.setup();
  render(
    <TooltipProvider delayDuration={0}>
      <Hint label="Open settings" keys={['Ctrl', ',']}>
        <button>g</button>
      </Hint>
    </TooltipProvider>,
  );
  await user.hover(screen.getByRole('button', { name: 'g' }));
  const tip = await screen.findByRole('tooltip');
  expect(tip).toHaveTextContent('Open settings');
  const caps = Array.from(tip.querySelectorAll('kbd')).map((k) => k.textContent);
  expect(caps).toEqual(['Ctrl', ',']);
});

test('keycaps_carry_no_theme_dependent_tooltip_classes', async () => {
  const user = userEvent.setup();
  render(
    <TooltipProvider delayDuration={0}>
      <Hint label="Open settings" keys={['Ctrl', ',']}>
        <button>g</button>
      </Hint>
    </TooltipProvider>,
  );
  await user.hover(screen.getByRole('button', { name: 'g' }));
  await screen.findByRole('tooltip');
  const content = document.querySelector('[data-slot="tooltip-content"]') as HTMLElement;
  // The dark surface styles its keycaps once, on the tooltip itself.
  expect(content.className).toContain('[&_[data-slot=kbd]]:bg-white/15');
  expect(content.className).toContain('[&_[data-slot=kbd]]:text-white');
  const caps = content.querySelectorAll('kbd[data-slot="kbd"]');
  expect(caps).toHaveLength(2);
  for (const k of caps) {
    expect(k.className).not.toMatch(/tooltip-content|text-background/);
  }
});

test('waits_for_the_delay', async () => {
  vi.useFakeTimers();
  // RTL's async wrapper waits on a real timer it cannot see through vitest fake
  // timers, so user-event would hang here; Radix opens on a mouse pointermove.
  render(
    <TooltipProvider delayDuration={HINT_DELAY_MS}>
      <Hint label="Open settings">
        <button>g</button>
      </Hint>
    </TooltipProvider>,
  );
  fireEvent.pointerMove(screen.getByRole('button', { name: 'g' }), { pointerType: 'mouse' });
  expect(screen.queryByRole('tooltip')).toBeNull();
  await act(async () => {
    vi.advanceTimersByTime(HINT_DELAY_MS);
  });
  expect(screen.getByRole('tooltip')).toHaveTextContent('Open settings');
});

test('never_moves_focus', async () => {
  const user = userEvent.setup();
  render(
    <TooltipProvider delayDuration={0}>
      <input aria-label="field" />
      <Hint label="Open settings">
        <button>g</button>
      </Hint>
    </TooltipProvider>,
  );
  const input = screen.getByLabelText('field');
  input.focus();
  await user.hover(screen.getByRole('button', { name: 'g' }));
  await screen.findByRole('tooltip');
  expect(document.activeElement).toBe(input);
});
