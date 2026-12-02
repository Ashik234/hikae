import { cleanup, render, screen } from '@testing-library/react';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
import App from './App';

vi.mock('@tauri-apps/api/webviewWindow', () => ({ getCurrentWebviewWindow: vi.fn() }));

const setLabel = (label: string) =>
  vi.mocked(getCurrentWebviewWindow).mockReturnValue({ label } as ReturnType<typeof getCurrentWebviewWindow>);

beforeEach(() => {
  mockIPC((cmd) => {
    if (cmd === 'get_settings') return { theme: 'dark' };
    if (cmd === 'ui_info') return { accent: '#112233', backdrop: 'solid' };
    if (cmd === 'search_items' || cmd === 'frequent_items' || cmd === 'list_boards') return [];
    if (cmd.startsWith('plugin:event')) return 0;
  }, { shouldMockEvents: true });
  // The IPC mock does not implement listener teardown; unmounting calls it.
  (window as unknown as { __TAURI_EVENT_PLUGIN_INTERNALS__: Record<string, unknown> })
    .__TAURI_EVENT_PLUGIN_INTERNALS__.unregisterListener = () => {};
});

afterEach(() => {
  cleanup(); // unmount (and unlisten) before the IPC mock is torn down
  clearMocks();
});

test('renders popup for label popup', async () => {
  setLabel('popup');
  render(<App />);
  expect(await screen.findByLabelText('Search')).toBeInTheDocument();
});

test('renders settings and welcome by label', async () => {
  setLabel('settings');
  const { unmount } = render(<App />);
  expect(await screen.findByRole('heading', { name: 'Settings' })).toBeInTheDocument();
  unmount();
  setLabel('welcome');
  render(<App />);
  expect(await screen.findByRole('heading', { name: /Welcome/ })).toBeInTheDocument();
});

test('applies accent, backdrop and theme to <html>', async () => {
  setLabel('popup');
  render(<App />);
  await vi.waitFor(() => expect(document.documentElement.dataset.theme).toBe('dark'));
  expect(document.documentElement.dataset.backdrop).toBe('solid');
  expect(document.documentElement.style.getPropertyValue('--accent')).toBe('#112233');
});
