import { cleanup, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { TooltipProvider } from '@/components/ui/tooltip';
import { usePopupStore } from '../store';
import { fakeLayout, makeItem } from '../test-utils';
import type { ItemSummary } from '../types';
import Popup from './Popup';

let items: ItemSummary[];
let frequent: ItemSummary[];
let restoreLayout: () => void;

beforeEach(() => {
  restoreLayout = fakeLayout();
  items = [makeItem(1, { copyCount: 3, sourceApp: 'chrome.exe', preview: 'hello' }), makeItem(2), makeItem(3)];
  frequent = [];
  usePopupStore.getState().reset();
  usePopupStore.setState({ items: [], frequent: [], boards: [] });
  mockIPC(
    (cmd, args) => {
      if (cmd.startsWith('plugin:event')) return 0;
      switch (cmd) {
        case 'search_items':
          return items;
        case 'frequent_items':
          return frequent;
        case 'list_boards':
          return [];
        case 'item_detail':
          return null;
        case 'qr_svg':
          return '<svg viewBox="0 0 29 29"></svg>';
        default:
          void args;
          return null;
      }
    },
    { shouldMockEvents: true },
  );
  (window as unknown as { __TAURI_EVENT_PLUGIN_INTERNALS__: Record<string, unknown> })
    .__TAURI_EVENT_PLUGIN_INTERNALS__.unregisterListener = () => {};
});

afterEach(() => {
  cleanup();
  clearMocks();
  restoreLayout();
});

const renderPopup = async () => {
  const view = render(
    <TooltipProvider delayDuration={0}>
      <Popup />
    </TooltipProvider>,
  );
  await usePopupStore.getState().refresh();
  await screen.findAllByRole('option');
  return view;
};

const search = () => screen.getByLabelText('Search');

async function tipFor(target: HTMLElement) {
  await userEvent.hover(target);
  const tip = await screen.findByRole('tooltip');
  expect(document.activeElement).toBe(search());
  return tip;
}

const caps = (tip: HTMLElement) => Array.from(tip.querySelectorAll('kbd')).map((k) => k.textContent);

test('gear_hint', async () => {
  await renderPopup();
  const tip = await tipFor(screen.getByRole('button', { name: 'Settings' }));
  expect(tip).toHaveTextContent('Open settings');
  expect(caps(tip)).toEqual(['Ctrl', ',']);
});

test('combine_copies_hint', async () => {
  await renderPopup();
  const tip = await tipFor(screen.getByRole('button', { name: 'Combine copies' }));
  expect(tip).toHaveTextContent('Join the next text copies into one item');
});

test('row_copy_count_hint', async () => {
  await renderPopup();
  const tip = await tipFor(screen.getByText('×3'));
  expect(tip).toHaveTextContent('Copied 3 times');
});

test('row_app_hint', async () => {
  await renderPopup();
  const tip = await tipFor(screen.getByText('chrome'));
  expect(tip).toHaveTextContent('Show only from chrome');
});

test('frequent_chip_hint_is_the_title', async () => {
  frequent = [makeItem(7, { title: 'Quarterly report', preview: 'body text' })];
  await renderPopup();
  await vi.waitFor(() => expect(screen.getByRole('region', { name: 'Frequent' })).toBeInTheDocument());
  const chip = within(screen.getByRole('region', { name: 'Frequent' })).getByRole('button');
  const tip = await tipFor(chip);
  expect(tip).toHaveTextContent('Quarterly report');
});

test('frequent_chip_hint_for_a_secret_is_its_label_never_the_text', async () => {
  frequent = [makeItem(7, { secret: 'apiKey', title: 'SECRET-TEXT-123', preview: 'SECRET-TEXT-123' })];
  await renderPopup();
  await vi.waitFor(() => expect(screen.getByRole('region', { name: 'Frequent' })).toBeInTheDocument());
  const chip = within(screen.getByRole('region', { name: 'Frequent' })).getByRole('button');
  const tip = await tipFor(chip);
  expect(tip).toHaveTextContent('🔒 API key');
  expect(document.body.innerHTML).not.toContain('SECRET-TEXT-123');
});

test('qr_button_hint', async () => {
  await renderPopup();
  usePopupStore.setState({ previewOpen: true });
  const tip = await tipFor(await screen.findByRole('button', { name: 'QR' }));
  expect(tip).toHaveTextContent('Show as a QR code');
  expect(caps(tip)).toEqual(['Ctrl', 'Q']);
});

test('paste_all_hint_when_an_image_is_picked', async () => {
  items = [makeItem(1), makeItem(2, { kind: 'image', preview: '' }), makeItem(3)];
  await renderPopup();
  usePopupStore.getState().toggleMulti(1);
  usePopupStore.getState().toggleMulti(2);
  const btn = await screen.findByRole('button', { name: 'Paste all' });
  expect(btn).toBeDisabled();
  const tip = await tipFor(btn.parentElement as HTMLElement);
  expect(tip).toHaveTextContent('Paste all works with text only');
  expect(btn.parentElement).not.toHaveAttribute('tabindex');
});

test('searching_footer_hint', async () => {
  await renderPopup();
  await userEvent.type(search(), 'a');
  const hint = screen.getByText('preview', { exact: false, selector: '.footer-hint' });
  const tip = await tipFor(hint);
  expect(tip).toHaveTextContent('Move with ↑/↓, then press Space');
});

test('no_title_attributes_left', async () => {
  items = [makeItem(1, { copyCount: 3, sourceApp: 'chrome.exe' }), makeItem(2, { kind: 'image', preview: '' }), makeItem(3)];
  frequent = [makeItem(7, { title: 'Chip' })];
  const { container } = await renderPopup();
  usePopupStore.setState({ previewOpen: true });
  usePopupStore.getState().toggleMulti(1);
  usePopupStore.getState().toggleMulti(2);
  await screen.findByRole('button', { name: 'Paste all' });
  await screen.findByRole('button', { name: 'QR' });
  expect(container.querySelectorAll('[title]')).toHaveLength(0);
});
