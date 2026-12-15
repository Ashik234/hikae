import { cleanup, render, screen } from '@testing-library/react';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { usePopupStore } from '../store';
import { makeItem } from '../test-utils';
import BoardPicker from './BoardPicker';

beforeEach(() => {
  usePopupStore.getState().reset();
  mockIPC(() => null);
});

afterEach(() => {
  cleanup();
  clearMocks();
});

test('board_picker_has_surface_slots', () => {
  usePopupStore.setState({
    items: [makeItem(1)],
    boards: [{ id: 5, name: 'Work', position: 1, isSystem: false, isSnippets: false, itemCount: 0 }],
    pickerOpen: true,
    pickerItemId: 1,
  });
  render(<BoardPicker />);
  expect(screen.getByRole('dialog', { name: 'Add to board' })).toHaveAttribute('data-slot', 'picker');
  const options = screen.getAllByRole('option');
  expect(options.length).toBeGreaterThan(0);
  for (const o of options) expect(o).toHaveAttribute('data-slot', 'picker-option');
});
