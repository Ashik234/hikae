import { cleanup, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import type { Settings } from '../types';
import Welcome from './Welcome';

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];

const settings: Settings = {
  hotkey: 'Super+Alt+V',
  autostart: true,
  theme: 'system',
  fetchLinkMeta: true,
  ignoreApps: [],
  maxItems: 1000,
  maxAgeDays: 30,
  welcomeDone: false,
  lastUpdateCheck: null,
  lastVacuum: null,
};

beforeEach(() => {
  calls = [];
  mockIPC(
    (cmd, args) => {
      if (cmd.startsWith('plugin:event')) return 0;
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      switch (cmd) {
        case 'get_settings':
          return settings;
        case 'ui_info':
          return {
            accent: '#0078d4',
            backdrop: 'solid',
            hotkey: 'Control+Alt+V',
            hotkeyFellBack: true,
            ocrAvailable: true,
            storeRecovered: false,
          };
        case 'update_settings':
          return (args as { settings: Settings }).settings;
        default:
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
});

test('welcome got it acknowledges with toggles', async () => {
  render(<Welcome />);
  expect(await screen.findByRole('heading', { name: /Welcome/ })).toBeInTheDocument();
  expect(await screen.findByText('Ctrl+Alt+V')).toBeInTheDocument();
  expect(screen.getByText(/Win\+Alt\+V is in use/)).toBeInTheDocument();

  const links = await screen.findByRole('checkbox', { name: /Fetch link titles and icons/ });
  const autostart = screen.getByRole('checkbox', { name: /Start Hikae when I sign in/ });
  expect(links).toBeChecked();
  expect(autostart).toBeChecked();
  await userEvent.click(links);
  expect(links).not.toBeChecked();

  await userEvent.click(screen.getByRole('button', { name: 'Got it' }));
  await vi.waitFor(() =>
    expect(calls.filter((c) => c.cmd === 'acknowledge_welcome')).toEqual([
      { cmd: 'acknowledge_welcome', args: { fetchLinkMeta: false, autostart: true } },
    ]),
  );
});
