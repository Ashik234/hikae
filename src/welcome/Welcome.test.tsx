import { act, cleanup, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import type { Settings } from '../types';
import Welcome from './Welcome';

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let updateError: string | null;

const settings: Settings = {
  hotkey: 'Super+Alt+V',
  grabHotkey: 'Super+Shift+X',
  autostart: true,
  theme: 'system',
  fetchLinkMeta: true,
  ignoreApps: [],
  maxItems: 1000,
  maxAgeDays: 30,
  welcomeDone: false,
  lastUpdateCheck: null,
  autoInstallUpdates: true,
  autoCheckUpdates: true,
  hideSecrets: true,
  secretTtlMinutes: 10,
  cleanLinks: true,
  cleanClipboardLinks: false,
  secretsMarked: false,
  quickPaste: false,
  quickPasteBoard: null,
  quickPasteKeys: 'ctrlAlt',
  viewerPanelWidth: null,
  tourSeen: false,
  whatsNewSeen: '0.1.4',
  lastVacuum: null,
  popupPlacement: 'cursor',
  popupPos: null,
};

beforeEach(() => {
  calls = [];
  updateError = null;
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
          if (updateError) return Promise.reject(updateError);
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

test('welcome toggles merge over settings changed elsewhere', async () => {
  render(<Welcome />);
  const autostart = await screen.findByRole('switch', { name: /Start Hikae when I sign in/ });
  // Settings window records a new shortcut meanwhile.
  await act(() => emit('settings-changed', { ...settings, hotkey: 'Control+Alt+K' }));
  await userEvent.click(autostart);
  await vi.waitFor(() =>
    expect(calls.filter((c) => c.cmd === 'update_settings').map((c) => c.args.settings)).toEqual([
      { ...settings, hotkey: 'Control+Alt+K', autostart: false },
    ]),
  );
  // The hotkey line is refreshed too.
  await vi.waitFor(() => expect(calls.filter((c) => c.cmd === 'ui_info')).toHaveLength(2));
});

test('welcome shows a save error', async () => {
  updateError = 'disk full';
  render(<Welcome />);
  await userEvent.click(await screen.findByRole('switch', { name: /Start Hikae when I sign in/ }));
  expect(await screen.findByRole('alert')).toHaveTextContent('disk full');
});

test('welcome got it acknowledges with toggles', async () => {
  render(<Welcome />);
  expect(await screen.findByRole('heading', { name: /Welcome/ })).toBeInTheDocument();
  expect(await screen.findByText('Ctrl+Alt+V')).toBeInTheDocument();
  expect(screen.getByText(/Win\+Alt\+V is in use/)).toBeInTheDocument();

  const links = await screen.findByRole('switch', { name: /Fetch link titles and icons/ });
  const autostart = screen.getByRole('switch', { name: /Start Hikae when I sign in/ });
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

test('welcome_keeps_value_and_shows_notice_when_not_saved', async () => {
  updateError = 'not-saved';
  render(<Welcome />);
  const autostart = await screen.findByRole('switch', { name: /Start Hikae when I sign in/ });
  expect(autostart).toBeChecked();
  await userEvent.click(autostart);
  expect(await screen.findByText("Settings couldn't be saved. Your changes apply until Hikae restarts.")).toBeInTheDocument();
  expect(autostart).not.toBeChecked();
  expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  expect(screen.queryByText('not-saved')).not.toBeInTheDocument();
});
