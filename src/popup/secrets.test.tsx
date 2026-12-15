import { act, cleanup, fireEvent, render, renderHook, screen } from '@testing-library/react';
import { TooltipProvider } from '@/components/ui/tooltip';
import userEvent from '@testing-library/user-event';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { usePopupStore } from '../store';
import { fakeLayout, makeItem } from '../test-utils';
import FrequentShelf from './FrequentShelf';
import ItemList from './ItemList';
import Preview from './Preview';
import { minutesLeft, useMinuteClock } from './secret';

const REAL = 'sk-live-REALSECRETVALUE1234567890';
const MASK = '••••••••••';

let restoreLayout: () => void;

beforeEach(() => {
  restoreLayout = fakeLayout();
  usePopupStore.getState().reset();
  mockIPC(
    (cmd, args) => {
      if (cmd.startsWith('plugin:event')) return 0;
      if (cmd === 'item_detail') {
        const id = (args as { id: number }).id;
        const summary = usePopupStore.getState().items.find((i) => i.id === id);
        return { summary, text: REAL, ocrText: null, ocrStatus: null, ocrWords: null, files: null, qr: null };
      }
      return null;
    },
    { shouldMockEvents: true },
  );
});

afterEach(() => {
  cleanup();
  clearMocks();
  restoreLayout();
  vi.useRealTimers();
});

const secretItem = (id: number, over = {}) =>
  makeItem(id, { preview: REAL, secret: 'apiKey', title: REAL, domain: REAL, ...over });

test('secret_card_is_masked', () => {
  for (const kind of ['text', 'code', 'link', 'color', 'json'] as const) {
    usePopupStore.setState({ items: [secretItem(1, { kind })], selected: 0 });
    const { container, unmount } = render(<ItemList />, { wrapper: TooltipProvider });
    expect(screen.getByText(MASK)).toBeInTheDocument();
    expect(screen.getByText('🔒 API key')).toBeInTheDocument();
    expect(container.ownerDocument.body.innerHTML).not.toContain(REAL);
    unmount();
  }
});

test('secret_card_labels', () => {
  const labels = { apiKey: 'API key', token: 'Token', card: 'Card number', privateKey: 'Private key' } as const;
  for (const [secret, label] of Object.entries(labels)) {
    usePopupStore.setState({ items: [secretItem(1, { secret })], selected: 0 });
    const { unmount } = render(<ItemList />, { wrapper: TooltipProvider });
    expect(screen.getByText(`🔒 ${label}`)).toBeInTheDocument();
    unmount();
  }
});

test('secret_card_shows_expiry', () => {
  usePopupStore.setState({ items: [secretItem(1, { expiresAt: Date.now() + 7.2 * 60_000 })], selected: 0 });
  render(<ItemList />, { wrapper: TooltipProvider });
  expect(screen.getByText('deletes in 8 min')).toBeInTheDocument();
});

test('secret_card_without_expiry_has_no_deletes_text', () => {
  usePopupStore.setState({ items: [secretItem(1)], selected: 0 });
  render(<ItemList />, { wrapper: TooltipProvider });
  expect(screen.queryByText(/deletes in/)).not.toBeInTheDocument();
});

test('shelf_never_shows_secret_text', () => {
  usePopupStore.setState({ frequent: [secretItem(1)] });
  const { container } = render(<FrequentShelf />, { wrapper: TooltipProvider });
  expect(container.ownerDocument.body.innerHTML).not.toContain(REAL);
});

test('minutesLeft_rounds_up_with_minimum_one', () => {
  const now = 1_000_000;
  expect(minutesLeft(now + 60_001, now)).toBe(2);
  expect(minutesLeft(now + 1, now)).toBe(1);
  expect(minutesLeft(now - 5_000, now)).toBe(1);
  expect(minutesLeft(now + 60_000, now)).toBe(1);
});

describe('preview', () => {
  const open = () => {
    usePopupStore.setState({ items: [secretItem(1), secretItem(2)], selected: 0, previewOpen: true });
    return render(<Preview />, { wrapper: TooltipProvider });
  };

  test('preview_masked_until_show', async () => {
    const { container } = open();
    expect(screen.getByText(MASK)).toBeInTheDocument();
    expect(container.ownerDocument.body.innerHTML).not.toContain(REAL);
    await userEvent.click(screen.getByRole('button', { name: 'Show' }));
    expect(await screen.findByText(REAL)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Hide' })).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Hide' }));
    expect(screen.queryByText(REAL)).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Show' })).toBeInTheDocument();
  });

  test('moving_selection_masks_again', async () => {
    open();
    await userEvent.click(screen.getByRole('button', { name: 'Show' }));
    await screen.findByText(REAL);
    act(() => usePopupStore.setState({ selected: 1 }));
    expect(screen.queryByText(REAL)).not.toBeInTheDocument();
    act(() => usePopupStore.setState({ selected: 0 }));
    expect(screen.queryByText(REAL)).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Show' })).toBeInTheDocument();
  });

  test('hiding_the_popup_masks_again', async () => {
    open();
    await userEvent.click(screen.getByRole('button', { name: 'Show' }));
    await screen.findByText(REAL);
    act(() => usePopupStore.getState().reset());
    act(() => usePopupStore.setState({ items: [secretItem(1)], selected: 0, previewOpen: true }));
    expect(screen.queryByText(REAL)).not.toBeInTheDocument();
  });

  test('visibility_hidden_masks_again', async () => {
    open();
    await userEvent.click(screen.getByRole('button', { name: 'Show' }));
    await screen.findByText(REAL);
    renderHook(() => useMinuteClock());
    const spy = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    act(() => void fireEvent(document, new Event('visibilitychange')));
    spy.mockRestore();
    expect(screen.queryByText(REAL)).not.toBeInTheDocument();
  });

  test('popup_hidden_event_masks_again', async () => {
    usePopupStore.setState({ originalShownId: 1 });
    open();
    await userEvent.click(screen.getByRole('button', { name: 'Show' }));
    await screen.findByText(REAL);
    renderHook(() => useMinuteClock());
    await act(() => emit('popup-hidden'));
    expect(usePopupStore.getState()).toMatchObject({ revealedId: null, originalShownId: null });
    expect(screen.queryByText(REAL)).not.toBeInTheDocument();
  });
});

describe('minute clock', () => {
  test('ticks once a minute while visible and stops when hidden', () => {
    // Pinned, so the mount tick and reset() read the same time (they raced on a ms edge).
    vi.useFakeTimers();
    vi.setSystemTime(1_765_000_000_000);
    usePopupStore.getState().reset();
    const before = usePopupStore.getState().clock;
    renderHook(() => useMinuteClock());
    expect(usePopupStore.getState().clock).toBe(before);
    act(() => void vi.advanceTimersByTime(59_000));
    expect(usePopupStore.getState().clock).toBe(before);
    act(() => void vi.advanceTimersByTime(2_000));
    expect(usePopupStore.getState().clock).toBe(before + 60_000);

    const spy = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    act(() => void fireEvent(document, new Event('visibilitychange')));
    expect(vi.getTimerCount()).toBe(0);
    spy.mockRestore();
  });

  test('no interval is armed while hidden', () => {
    vi.useFakeTimers();
    const spy = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    renderHook(() => useMinuteClock());
    expect(vi.getTimerCount()).toBe(0);
    spy.mockRestore();
  });
});
