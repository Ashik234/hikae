import { act, cleanup, fireEvent, render } from '@testing-library/react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { DRAG_SETTLE_MS, useDragSave } from './useDragSave';

vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: vi.fn() }));

let saves: number;
let moved: () => void;

function Harness() {
  useDragSave();
  return <div data-tauri-drag-region data-testid="bar" />;
}

beforeEach(() => {
  vi.useFakeTimers();
  saves = 0;
  mockIPC((cmd) => {
    if (cmd === 'save_popup_position') saves += 1;
    return null;
  });
  vi.mocked(getCurrentWindow).mockReturnValue({
    onMoved: (cb: () => void) => {
      moved = cb;
      return Promise.resolve(() => {});
    },
  } as unknown as ReturnType<typeof getCurrentWindow>);
});

afterEach(() => {
  cleanup();
  clearMocks();
  vi.useRealTimers();
});

const settle = async () => {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(DRAG_SETTLE_MS + 10);
  });
};

test('a drag from the top bar saves once, after the window stops moving', async () => {
  const { getByTestId } = render(<Harness />);
  await act(async () => {});
  fireEvent.mouseDown(getByTestId('bar'), { button: 0 });
  moved();
  await act(async () => {
    await vi.advanceTimersByTimeAsync(100);
  });
  moved();
  expect(saves).toBe(0);
  await settle();
  expect(saves).toBe(1);
  moved();
  await settle();
  expect(saves).toBe(1);
});

test('moves Hikae makes itself never save', async () => {
  render(<Harness />);
  await act(async () => {});
  moved();
  await settle();
  expect(saves).toBe(0);
});

test('a click on the bar without a move disarms, so a later programmatic move does not save', async () => {
  const { getByTestId } = render(<Harness />);
  await act(async () => {});
  fireEvent.mouseDown(getByTestId('bar'), { button: 0 });
  fireEvent.mouseUp(getByTestId('bar'));
  moved();
  await settle();
  expect(saves).toBe(0);
});
