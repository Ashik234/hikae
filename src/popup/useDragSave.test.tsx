import { cleanup, fireEvent, render } from '@testing-library/react';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { useDragSave } from './useDragSave';

let begins: number;

function Harness() {
  useDragSave();
  return (
    <div data-tauri-drag-region data-testid="bar">
      <input data-testid="input" />
    </div>
  );
}

beforeEach(() => {
  begins = 0;
  mockIPC((cmd) => {
    if (cmd === 'popup_drag_begin') begins += 1;
    return null;
  });
});

afterEach(() => {
  cleanup();
  clearMocks();
});

test('a left press on the drag region tells the backend', () => {
  const { getByTestId } = render(<Harness />);
  fireEvent.mouseDown(getByTestId('bar'), { button: 0 });
  expect(begins).toBe(1);
});

test('presses on the input or with another button do not', () => {
  const { getByTestId } = render(<Harness />);
  fireEvent.mouseDown(getByTestId('input'), { button: 0 });
  fireEvent.mouseDown(getByTestId('bar'), { button: 2 });
  expect(begins).toBe(0);
});
