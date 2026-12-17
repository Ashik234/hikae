import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import type { Board, Settings as SettingsModel, UiInfo } from '../types';
import { pickOption } from '../test-utils';
import Settings from './Settings';

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let settings: SettingsModel;
let updateError: string | null;
let uiInfoResult: UiInfo;
let lastResult: unknown;
let installFails = false;
let tourError: string | null = null;
let checkGate: Promise<void> | null;
let settingsGate: Promise<void> | null;
let updateCheck: { info: { version: string; notes: string } | null; error: string | null };
let boardList: Board[];
let pauseInfo: { paused: boolean; until: number | null };
let appVersion: string;
let feedbackError: string | null;

const base: SettingsModel = {
  hotkey: 'Super+Alt+V',
  grabHotkey: 'Super+Shift+X',
  autostart: true,
  theme: 'system',
  fetchLinkMeta: true,
  ignoreApps: ['keepass.exe', '1password.exe'],
  maxItems: 1000,
  maxAgeDays: 30,
  welcomeDone: true,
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
  popupPlacement: 'remembered',
  popupPos: { x: 10, y: 20, monitor: '\\.\DISPLAY1' },
};

const ui: UiInfo = {
  accent: '#0078d4',
  backdrop: 'solid',
  hotkey: 'Super+Alt+V',
  hotkeyFellBack: false,
  grabHotkey: 'Super+Shift+X',
  ocrAvailable: true,
  storeRecovered: false,
  canSave: true,
  quickPasteTaken: [],
};

const called = (cmd: string) => calls.filter((c) => c.cmd === cmd);
const lastUpdate = () => {
  const updates = called('update_settings');
  return updates[updates.length - 1]?.args.settings as SettingsModel | undefined;
};

beforeEach(() => {
  calls = [];
  settings = { ...base, ignoreApps: [...base.ignoreApps] };
  updateError = null;
  uiInfoResult = ui;
  lastResult = { kind: 'idle' };
  installFails = false;
  tourError = null;
  checkGate = null;
  settingsGate = null;
  updateCheck = { info: null, error: null };
  pauseInfo = { paused: false, until: null };
  appVersion = '0.1.0';
  feedbackError = null;
  boardList = [
    { id: 1, name: 'Pinned', position: 0, isSystem: true, isSnippets: false, itemCount: 2 },
    { id: 2, name: 'Work', position: 1, isSystem: false, isSnippets: false, itemCount: 0 },
  ];
  mockIPC(
    async (cmd, args) => {
      if (cmd.startsWith('plugin:event')) return 0;
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      switch (cmd) {
        case 'get_settings':
          if (settingsGate) await settingsGate;
          return settings;
        case 'ui_info':
          return uiInfoResult;
        case 'update_settings':
          if (updateError) return Promise.reject(updateError);
          settings = (args as { settings: SettingsModel }).settings;
          return settings;
        case 'check_update':
          if (checkGate) await checkGate;
          if (updateCheck.error) return Promise.reject(updateCheck.error);
          return updateCheck.info;
        case 'install_update':
          return installFails ? Promise.reject('The update could not be installed. Try again later.') : null;
        case 'last_update_result':
          return lastResult;
        case 'pause_status':
          return pauseInfo;
        case 'list_boards':
          return boardList;
        case 'clear_history':
          return 3;
        case 'set_tour_seen':
          return tourError ? Promise.reject(tourError) : null;
        case 'open_feedback':
          return feedbackError ? Promise.reject(feedbackError) : null;
        case 'plugin:app|version':
          return appVersion;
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

/** Opens a select, reads its option labels, closes it again. */
const optionLabels = async (user: ReturnType<typeof userEvent.setup>, trigger: HTMLElement) => {
  await user.click(trigger);
  const labels = (await screen.findAllByRole('option')).map((o) => o.textContent);
  await user.keyboard('{Escape}');
  await vi.waitFor(() => expect(screen.queryByRole('option')).not.toBeInTheDocument());
  return labels;
};

const openSection = async (name: string) => {
  await userEvent.click(await screen.findByRole('button', { name }));
};

test('settings toggling link fetch calls updateSettings', async () => {
  render(<Settings />);
  const toggle = await screen.findByRole('switch', { name: /Fetch link titles and icons/ });
  expect(toggle).toBeChecked();
  await userEvent.click(toggle);
  await vi.waitFor(() => expect(lastUpdate()).toEqual({ ...base, fetchLinkMeta: false }));
  await vi.waitFor(() => expect(toggle).not.toBeChecked());
});

test('choosing_near_cursor_clears_saved_spot', async () => {
  render(<Settings />);
  const select = await screen.findByRole('combobox', { name: 'Popup opens' });
  expect(select).toHaveTextContent('Where I last moved it');
  await pickOption(userEvent.setup(), 'Popup opens', 'Near the text cursor');
  await vi.waitFor(() => expect(lastUpdate()).toEqual({ ...base, popupPlacement: 'cursor', popupPos: null }));
});

test('Show the tour again resets the tour', async () => {
  render(<Settings />);
  await userEvent.click(await screen.findByRole('button', { name: 'Show the tour again' }));
  await vi.waitFor(() => expect(called('set_tour_seen')).toHaveLength(1));
  expect(called('set_tour_seen')[0].args).toEqual({ seen: false });
  expect(await screen.findByText('The tour starts the next time you open Hikae.')).toBeInTheDocument();
});

test('Show the tour again reports a failure', async () => {
  tourError = 'boom';
  render(<Settings />);
  await userEvent.click(await screen.findByRole('button', { name: 'Show the tour again' }));
  expect(await screen.findByText('boom')).toBeInTheDocument();
  expect(screen.queryByText('The tour starts the next time you open Hikae.')).not.toBeInTheDocument();
});

test('ignore list add/remove', async () => {
  render(<Settings />);
  await openSection('Privacy');
  const input = await screen.findByRole('textbox', { name: 'App to ignore' });
  await userEvent.type(input, 'Slack');
  await userEvent.click(screen.getByRole('button', { name: 'Add' }));
  await vi.waitFor(() =>
    expect(lastUpdate()?.ignoreApps).toEqual(['keepass.exe', '1password.exe', 'slack.exe']),
  );
  expect(await screen.findByText('slack.exe')).toBeInTheDocument();

  await userEvent.click(screen.getByRole('button', { name: 'Remove keepass.exe' }));
  await vi.waitFor(() => expect(lastUpdate()?.ignoreApps).toEqual(['1password.exe', 'slack.exe']));
  await vi.waitFor(() => expect(screen.queryByText('keepass.exe')).not.toBeInTheDocument());
});

test('switching sections starts the new section at the top', async () => {
  render(<Settings />);
  await screen.findByRole('heading', { name: 'General' });
  const main = screen.getByRole('main');
  Object.defineProperty(main, 'scrollTop', { value: 400, writable: true });
  await openSection('Privacy');
  expect(main.scrollTop).toBe(0);
});

test('pause recording says what recording means', async () => {
  render(<Settings />);
  await openSection('Privacy');
  expect(await screen.findByText('On: every copy is saved to your history.')).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Resume' })).not.toBeInTheDocument();
});

test('pause recording while paused offers Resume', async () => {
  pauseInfo = { paused: true, until: null };
  render(<Settings />);
  await openSection('Privacy');
  expect(await screen.findByText('Paused until you resume. New copies are not saved.')).toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Resume' })).toBeEnabled();
});

test('clear history requires confirmation', async () => {
  render(<Settings />);
  await openSection('Privacy');
  await userEvent.click(await screen.findByRole('button', { name: 'Clear history…' }));
  let dialog = screen.getByRole('alertdialog');
  expect(called('clear_history')).toHaveLength(0);

  await userEvent.click(within(dialog).getByRole('button', { name: 'Cancel' }));
  expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
  expect(called('clear_history')).toHaveLength(0);

  await userEvent.click(screen.getByRole('button', { name: 'Clear history…' }));
  dialog = screen.getByRole('alertdialog');
  await userEvent.click(within(dialog).getByRole('button', { name: 'Clear history' }));
  await vi.waitFor(() => expect(called('clear_history')).toHaveLength(1));
  expect(await screen.findByText(/Removed 3 items/)).toBeInTheDocument();
});

test('hotkey conflict error is shown', async () => {
  updateError = 'Ctrl+Alt+K and the fallback Ctrl+Alt+V are both in use by other apps.';
  render(<Settings />);
  const button = await screen.findByRole('button', { name: /Change shortcut/ });
  await userEvent.click(button);
  fireEvent.keyDown(button, { key: 'k', code: 'KeyK', ctrlKey: true, altKey: true });
  await vi.waitFor(() => expect(lastUpdate()?.hotkey).toBe('Control+Alt+K'));
  expect(await screen.findByRole('alert')).toHaveTextContent('both in use by other apps');
  expect(settings.hotkey).toBe('Super+Alt+V');
});

test('grab_shortcut_row_shows_and_turns_off', async () => {
  uiInfoResult = { ...ui, grabHotkey: 'Super+Shift+X' };
  render(<Settings />);
  expect(await screen.findByText('Grab text shortcut')).toBeInTheDocument();
  expect(await screen.findByText('Win+Shift+X')).toBeInTheDocument();
  await userEvent.click(screen.getByRole('button', { name: 'Turn off' }));
  await vi.waitFor(() => expect(lastUpdate()?.grabHotkey).toBe(''));
});

test('grab shortcut in use by another app says so', async () => {
  uiInfoResult = { ...ui, grabHotkey: null };
  render(<Settings />);
  expect(await screen.findByText('Win+Shift+X is in use by another app. Choose another.')).toBeInTheDocument();
});

test('grab shortcut equal to the active popup key says so', async () => {
  settings = { ...base, hotkey: 'Super+Alt+V', grabHotkey: 'Control+Alt+V' };
  uiInfoResult = { ...ui, hotkey: 'Control+Alt+V', hotkeyFellBack: true, grabHotkey: null };
  render(<Settings />);
  expect(await screen.findByText('Same as the Hikae shortcut. Choose another.')).toBeInTheDocument();
});

test('shift-only and Tab presses are never recorded as the shortcut', async () => {
  render(<Settings />);
  const button = await screen.findByRole('button', { name: /Change shortcut/ });
  await userEvent.click(button);
  fireEvent.keyDown(button, { key: 'A', code: 'KeyA', shiftKey: true });
  fireEvent.keyDown(button, { key: 'k', code: 'KeyK' });
  expect(button).toHaveTextContent(/Press a shortcut/);

  // Shift+Tab leaves recording and lets focus move on.
  const allowed = fireEvent.keyDown(button, { key: 'Tab', code: 'Tab', shiftKey: true });
  expect(allowed).toBe(true);
  expect(button).toHaveTextContent('Change shortcut');

  await userEvent.click(button);
  fireEvent.keyDown(button, { key: 'Escape', code: 'Escape' });
  expect(button).toHaveTextContent('Change shortcut');
  expect(called('update_settings')).toHaveLength(0);
});

test('retention forever sends null', async () => {
  render(<Settings />);
  await openSection('Privacy');
  await screen.findByRole('combobox', { name: 'Keep at most' });
  await pickOption(userEvent.setup(), 'Keep at most', 'No limit');
  await vi.waitFor(() => expect(lastUpdate()?.maxItems).toBeNull());
  expect(lastUpdate()?.maxAgeDays).toBe(30);

  await pickOption(userEvent.setup(), 'Keep items for', 'Forever');
  await vi.waitFor(() => expect(lastUpdate()?.maxAgeDays).toBeNull());
  expect(lastUpdate()?.maxItems).toBeNull();
});

test('privacy_secrets_section', async () => {
  const user = userEvent.setup();
  render(<Settings />);
  await openSection('Privacy');
  expect(await screen.findByRole('heading', { name: 'Secrets' })).toBeInTheDocument();
  const toggle = screen.getByRole('switch', { name: 'Hide and delete secrets' });
  expect(toggle).toBeChecked();
  const select = screen.getByRole('combobox', { name: 'Delete after' });
  expect(select).toBeEnabled();
  expect(select).toHaveTextContent('10 minutes');
  expect(await optionLabels(user, select)).toEqual([
    '1 minute',
    '5 minutes',
    '10 minutes',
    '30 minutes',
    '1 hour',
    'Never',
  ]);

  await pickOption(user, 'Delete after', 'Never');
  await vi.waitFor(() => expect(lastUpdate()?.secretTtlMinutes).toBeNull());
  await pickOption(user, 'Delete after', '1 hour');
  await vi.waitFor(() => expect(lastUpdate()?.secretTtlMinutes).toBe(60));

  await userEvent.click(toggle);
  await vi.waitFor(() => expect(lastUpdate()?.hideSecrets).toBe(false));
  await vi.waitFor(() => expect(screen.getByRole('combobox', { name: 'Delete after' })).toBeDisabled());
});

test('quick_paste_section', async () => {
  const user = userEvent.setup();
  uiInfoResult = { ...ui, quickPasteTaken: ['Control+Alt+3'] };
  render(<Settings />);
  const heading = await screen.findByRole('heading', { name: 'Quick paste' });
  expect(screen.getByText('Grab text shortcut').compareDocumentPosition(heading)).toBe(
    Node.DOCUMENT_POSITION_FOLLOWING,
  );
  const toggle = screen.getByRole('switch', { name: 'Paste board items with hotkeys' });
  const board = screen.getByRole('combobox', { name: 'Board' });
  const keys = screen.getByRole('combobox', { name: 'Keys' });
  expect(toggle).not.toBeChecked();
  expect(board).toBeDisabled();
  expect(keys).toBeDisabled();
  // The board list loads after the section renders.
  await vi.waitFor(() => expect(board).toHaveTextContent('Pinned'));
  expect(await screen.findByText('Some keys are used by another app: Ctrl+Alt+3')).toBeInTheDocument();

  await userEvent.click(toggle);
  await vi.waitFor(() => expect(lastUpdate()?.quickPaste).toBe(true));
  await vi.waitFor(() => expect(keys).toBeEnabled());
  expect(board).toBeEnabled();
  expect(called('ui_info').length).toBeGreaterThan(1);
  expect(await optionLabels(user, board)).toEqual(['Pinned', 'Work']);
  expect(await optionLabels(user, keys)).toEqual([
    'Ctrl+Alt+1–9',
    'Ctrl+Shift+1–9',
    'Alt+Shift+1–9',
  ]);

  await pickOption(user, 'Board', 'Work');
  await vi.waitFor(() => expect(lastUpdate()?.quickPasteBoard).toBe(2));
  await pickOption(user, 'Board', 'Pinned');
  await vi.waitFor(() => expect(lastUpdate()?.quickPasteBoard).toBeNull());
  await pickOption(user, 'Keys', 'Alt+Shift+1–9');
  await vi.waitFor(() => expect(lastUpdate()?.quickPasteKeys).toBe('altShift'));
});

const withSnippets: Board[] = [
  { id: 2, name: 'Snippets', position: 0, isSystem: true, isSnippets: true, itemCount: 0 },
  { id: 1, name: 'Pinned', position: 1, isSystem: true, isSnippets: false, itemCount: 2 },
  { id: 3, name: 'Work', position: 2, isSystem: false, isSnippets: false, itemCount: 0 },
];

test('boards_built_in_boards_can_be_renamed_but_not_deleted', async () => {
  boardList = withSnippets;
  render(<Settings />);
  await openSection('Boards');
  expect(await screen.findByRole('button', { name: 'Rename Work' })).toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Delete Work' })).toBeInTheDocument();
  for (const name of ['Pinned', 'Snippets']) {
    expect(screen.getByRole('button', { name: `Rename ${name}` })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: `Delete ${name}` })).not.toBeInTheDocument();
  }
});

test('quick_paste_board_defaults_to_pinned_not_snippets', async () => {
  boardList = withSnippets;
  settings = { ...settings, quickPaste: true, quickPasteBoard: null };
  render(<Settings />);
  const user = userEvent.setup();
  const board = await screen.findByRole('combobox', { name: 'Board' });
  await vi.waitFor(() => expect(board).toHaveTextContent('Pinned'));
  expect(await optionLabels(user, board)).toEqual(['Pinned', 'Snippets', 'Work']);
  await pickOption(user, 'Board', 'Snippets');
  await vi.waitFor(() => expect(lastUpdate()?.quickPasteBoard).toBe(2));
  await pickOption(user, 'Board', 'Pinned');
  await vi.waitFor(() => expect(lastUpdate()?.quickPasteBoard).toBeNull());
});

test('privacy_secrets_not_saved_keeps_value', async () => {
  updateError = 'not-saved';
  render(<Settings />);
  await openSection('Privacy');
  const toggle = await screen.findByRole('switch', { name: 'Hide and delete secrets' });
  await userEvent.click(toggle);
  expect(await screen.findByText("Settings couldn't be saved. Your changes apply until Hikae restarts.")).toBeInTheDocument();
  expect(toggle).not.toBeChecked();
  expect(screen.queryByRole('alert')).not.toBeInTheDocument();
});

test("About: lists What's new for the running version", async () => {
  appVersion = '0.1.5';
  render(<Settings />);
  await openSection('About');
  expect(await screen.findByRole('heading', { name: "What's new in this version" })).toBeInTheDocument();
  expect(screen.getByText('Tour of Hikae.')).toBeInTheDocument();
  expect(screen.getByText(/^Also fixed:/)).toBeInTheDocument();
});

test("About: no What's new without notes for the version", async () => {
  render(<Settings />);
  await openSection('About');
  await screen.findByText('version 0.1.0');
  expect(screen.queryByRole('heading', { name: "What's new in this version" })).toBeNull();
});

test('About: How Hikae handles your data opens the privacy page', async () => {
  render(<Settings />);
  await openSection('About');
  expect(await screen.findByRole('heading', { name: 'Privacy' })).toBeInTheDocument();
  await userEvent.click(screen.getByRole('button', { name: 'How Hikae handles your data' }));
  expect(called('open_privacy')).toHaveLength(1);
});

test('About: Feedback buttons open the bug and idea forms', async () => {
  render(<Settings />);
  await openSection('About');
  expect(await screen.findByRole('heading', { name: 'Feedback' })).toBeInTheDocument();
  expect(
    screen.getByText('Opens GitHub in your browser with your Hikae and Windows versions filled in. Nothing from your history is sent.'),
  ).toBeInTheDocument();
  await userEvent.click(screen.getByRole('button', { name: 'Report a bug' }));
  await userEvent.click(screen.getByRole('button', { name: 'Suggest an idea' }));
  expect(called('open_feedback').map((c) => c.args)).toEqual([{ kind: 'bug' }, { kind: 'idea' }]);
});

test('About: a failed feedback open shows an error that a later success clears', async () => {
  feedbackError = "Couldn't open the browser.";
  render(<Settings />);
  await openSection('About');
  await userEvent.click(await screen.findByRole('button', { name: 'Report a bug' }));
  expect(await screen.findByText("Couldn't open the browser.")).toHaveAttribute('role', 'alert');
  feedbackError = null;
  await userEvent.click(screen.getByRole('button', { name: 'Suggest an idea' }));
  await vi.waitFor(() => expect(screen.queryByText("Couldn't open the browser.")).toBeNull());
});

test('About: Check for updates automatically sits above automatic installs and explains itself', async () => {
  render(<Settings />);
  await openSection('About');
  const check = await screen.findByRole('switch', { name: /Check for updates automatically/ });
  const install = screen.getByRole('switch', { name: /Install updates automatically/ });
  expect(check.compareDocumentPosition(install) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(screen.getByText('Every 6 hours. Hikae only asks GitHub for the latest version number.')).toBeInTheDocument();
});

test('About: Check for updates still works with automatic checks off', async () => {
  settings = { ...base, autoCheckUpdates: false };
  render(<Settings />);
  await openSection('About');
  expect(await screen.findByRole('switch', { name: /Check for updates automatically/ })).not.toBeChecked();
  await userEvent.click(screen.getByRole('button', { name: 'Check for updates' }));
  expect(await screen.findByText('Hikae is up to date.')).toBeInTheDocument();
  expect(called('check_update')).toHaveLength(1);
});

test('About: check for updates reports up to date and not configured', async () => {
  render(<Settings />);
  await openSection('About');
  await userEvent.click(await screen.findByRole('button', { name: 'Check for updates' }));
  expect(await screen.findByText('Hikae is up to date.')).toBeInTheDocument();

  updateCheck = { info: null, error: 'Updates are not configured in this build.' };
  await userEvent.click(screen.getByRole('button', { name: 'Check for updates' }));
  expect(await screen.findByText('Updates are not configured in this build.')).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Install and restart' })).not.toBeInTheDocument();
  expect(called('install_update')).toHaveLength(0);
});

test('About: a check that finds an update installs it right away', async () => {
  updateCheck = { info: { version: '0.2.0', notes: '' }, error: null };
  render(<Settings />);
  await openSection('About');
  await userEvent.click(await screen.findByRole('button', { name: 'Check for updates' }));
  expect(await screen.findByText('Installing Hikae 0.2.0. Hikae will restart.')).toBeInTheDocument();
  expect(called('install_update')).toHaveLength(1);
  expect(screen.getByRole('button', { name: 'Check for updates' })).toBeDisabled();
});

test('About: a failed install after a check offers Install again', async () => {
  updateCheck = { info: { version: '0.2.0', notes: '' }, error: null };
  installFails = true;
  render(<Settings />);
  await openSection('About');
  await userEvent.click(await screen.findByRole('button', { name: 'Check for updates' }));
  expect(await screen.findByText('The update could not be installed. Try again later.')).toBeInTheDocument();
  expect(screen.getByText('Hikae 0.2.0 is available.')).toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Install and restart' })).toBeInTheDocument();
});

test('About shows a silent install started elsewhere', async () => {
  lastResult = { kind: 'installing', version: '0.2.0' };
  render(<Settings />);
  await openSection('About');
  expect(await screen.findByText('Installing Hikae 0.2.0. Hikae will restart.')).toBeInTheDocument();
});

test('About shows the stored result of a check that finished before it opened', async () => {
  lastResult = { kind: 'notConfigured', message: 'Updates are not configured in this build.' };
  render(<Settings />);
  await openSection('About');
  expect(await screen.findByText('Updates are not configured in this build.')).toBeInTheDocument();
});

test('About keeps Install available after an install failure', async () => {
  lastResult = { kind: 'available', version: '0.2.0' };
  installFails = true;
  render(<Settings />);
  await openSection('About');
  await userEvent.click(await screen.findByRole('button', { name: 'Install and restart' }));
  expect(await screen.findByText('The update could not be installed. Try again later.')).toBeInTheDocument();
  expect(screen.getByText('Hikae 0.2.0 is available.')).toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Install and restart' })).toBeInTheDocument();
});

test('auto_install_toggle_saves_setting', async () => {
  render(<Settings />);
  await openSection('About');
  const toggle = await screen.findByRole('switch', { name: 'Install updates automatically' });
  await vi.waitFor(() => expect(toggle).toBeChecked());
  await userEvent.click(toggle);
  await vi.waitFor(() => expect(lastUpdate()).toEqual({ ...base, autoInstallUpdates: false }));
  await vi.waitFor(() => expect(toggle).not.toBeChecked());
});

test('auto_install_toggle_keeps_value_and_shows_notice_when_not_saved', async () => {
  updateError = 'not-saved';
  render(<Settings />);
  await openSection('About');
  const toggle = await screen.findByRole('switch', { name: 'Install updates automatically' });
  await vi.waitFor(() => expect(toggle).toBeChecked());
  await userEvent.click(toggle);
  expect(await screen.findByText(NOTICE)).toBeInTheDocument();
  expect(toggle).not.toBeChecked();
});

test('About: with automatic installs off a check only reports the update', async () => {
  settings = { ...base, autoInstallUpdates: false };
  updateCheck = { info: { version: '0.2.0', notes: '' }, error: null };
  render(<Settings />);
  await openSection('About');
  await vi.waitFor(() =>
    expect(screen.getByRole('switch', { name: 'Install updates automatically' })).not.toBeChecked(),
  );
  await userEvent.click(screen.getByRole('button', { name: 'Check for updates' }));
  expect(await screen.findByText('Hikae 0.2.0 is available.')).toBeInTheDocument();
  expect(called('install_update')).toHaveLength(0);
  expect(screen.getByRole('button', { name: 'Install and restart' })).toBeInTheDocument();
});

test('About: unticking automatic installs while a check runs keeps the update from installing', async () => {
  updateCheck = { info: { version: '0.2.0', notes: '' }, error: null };
  let release!: () => void;
  checkGate = new Promise<void>((r) => (release = r));
  render(<Settings />);
  await openSection('About');
  const toggle = await screen.findByRole('switch', { name: 'Install updates automatically' });
  await vi.waitFor(() => expect(toggle).toBeChecked());
  await userEvent.click(screen.getByRole('button', { name: 'Check for updates' }));
  await userEvent.click(toggle);
  await vi.waitFor(() => expect(toggle).not.toBeChecked());
  release();
  expect(await screen.findByText('Hikae 0.2.0 is available.')).toBeInTheDocument();
  expect(called('install_update')).toHaveLength(0);
});

test('About: Check for updates waits for the settings to load', async () => {
  let release!: () => void;
  settingsGate = new Promise<void>((r) => (release = r));
  render(<Settings />);
  await openSection('About');
  expect(screen.getByRole('button', { name: 'Check for updates' })).toBeDisabled();
  release();
  await vi.waitFor(() => expect(screen.getByRole('button', { name: 'Check for updates' })).toBeEnabled());
});

const NOTICE = "Settings couldn't be saved. Your changes apply until Hikae restarts.";

test('shows_not_saved_notice_on_open_when_cannot_save', async () => {
  uiInfoResult = { ...ui, canSave: false };
  render(<Settings />);
  expect(await screen.findByText(NOTICE)).toBeInTheDocument();
});

test('shows_notice_when_save_returns_not_saved_and_keeps_value', async () => {
  updateError = 'not-saved';
  render(<Settings />);
  const toggle = await screen.findByRole('switch', { name: /Fetch link titles and icons/ });
  expect(screen.queryByText(NOTICE)).not.toBeInTheDocument();
  await userEvent.click(toggle);
  expect(await screen.findByText(NOTICE)).toBeInTheDocument();
  expect(toggle).not.toBeChecked();
  expect(screen.queryByRole('alert')).not.toBeInTheDocument();
});

test('About shows a failed tray install with the failure message and Install again', async () => {
  lastResult = {
    kind: 'installFailed',
    version: '0.2.0',
    message: 'The update could not be installed. Try again later.',
  };
  render(<Settings />);
  await openSection('About');
  expect(await screen.findByText('The update could not be installed. Try again later.')).toBeInTheDocument();
  expect(screen.getByText('Hikae 0.2.0 is available.')).toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Install and restart' })).toBeInTheDocument();
});

test('About: install refused because a download is running shows the busy text, not Installing', async () => {
  lastResult = { kind: 'available', version: '0.2.0' };
  const busy = 'The update is already being downloaded. Try again in a minute.';
  render(<Settings />);
  await openSection('About');
  installFails = false;
  mockIPC(
    (cmd) => {
      if (cmd.startsWith('plugin:event')) return 0;
      if (cmd === 'install_update') return Promise.reject(busy);
      if (cmd === 'get_settings') return settings;
      if (cmd === 'last_update_result') return lastResult;
      return null;
    },
    { shouldMockEvents: true },
  );
  await userEvent.click(await screen.findByRole('button', { name: 'Install and restart' }));
  expect(await screen.findByText(busy)).toBeInTheDocument();
  expect(screen.getByText('Hikae 0.2.0 is available.')).toBeInTheDocument();
  expect(screen.queryByText(/Installing Hikae/)).not.toBeInTheDocument();
});

test('privacy_links_section', async () => {
  render(<Settings />);
  await openSection('Privacy');
  expect(await screen.findByRole('heading', { name: 'Links' })).toBeInTheDocument();
  const clean = screen.getByRole('switch', { name: 'Clean tracking from links' });
  const now = screen.getByRole('switch', { name: 'Also clean the clipboard right away' });
  expect(clean).toBeChecked();
  expect(now).not.toBeChecked();
  expect(now).toBeEnabled();

  await userEvent.click(now);
  await vi.waitFor(() => expect(lastUpdate()?.cleanClipboardLinks).toBe(true));
  await userEvent.click(clean);
  await vi.waitFor(() => expect(lastUpdate()?.cleanLinks).toBe(false));
  await vi.waitFor(() => expect(screen.getByRole('switch', { name: 'Also clean the clipboard right away' })).toBeDisabled());
});

test('privacy_links_not_saved_keeps_value', async () => {
  updateError = 'not-saved';
  render(<Settings />);
  await openSection('Privacy');
  const clean = await screen.findByRole('switch', { name: 'Clean tracking from links' });
  await userEvent.click(clean);
  expect(await screen.findByText("Settings couldn't be saved. Your changes apply until Hikae restarts.")).toBeInTheDocument();
  expect(clean).not.toBeChecked();
});

test('every_dropdown_renders_its_current_choice', async () => {
  settings = { ...base, secretTtlMinutes: null, maxItems: null, maxAgeDays: null, quickPaste: true, quickPasteBoard: null };
  render(<Settings />);
  const board = await screen.findByRole('combobox', { name: 'Board' });
  await vi.waitFor(() => expect(board).toHaveTextContent('Pinned'));
  expect(screen.getByRole('combobox', { name: 'Keys' })).toHaveTextContent('Ctrl+Alt+1–9');
  expect(screen.getByRole('combobox', { name: 'Theme' })).toHaveTextContent('Same as Windows');
  await openSection('Privacy');
  expect(await screen.findByRole('combobox', { name: 'Delete after' })).toHaveTextContent('Never');
  expect(screen.getByRole('combobox', { name: 'Keep at most' })).toHaveTextContent('No limit');
  expect(screen.getByRole('combobox', { name: 'Keep items for' })).toHaveTextContent('Forever');
});

test('none_choices_save_null', async () => {
  const user = userEvent.setup();
  render(<Settings />);
  await openSection('Privacy');
  await screen.findByRole('combobox', { name: 'Delete after' });
  await pickOption(user, 'Delete after', 'Never');
  await vi.waitFor(() => expect(lastUpdate()?.secretTtlMinutes).toBeNull());
  await pickOption(user, 'Keep at most', 'No limit');
  await vi.waitFor(() => expect(lastUpdate()?.maxItems).toBeNull());
  await pickOption(user, 'Keep items for', 'Forever');
  await vi.waitFor(() => expect(lastUpdate()?.maxAgeDays).toBeNull());
});

test('quick_board_before_boards_load', async () => {
  boardList = [];
  const errors = vi.spyOn(console, 'error').mockImplementation(() => {});
  settings = { ...base, quickPaste: true };
  render(<Settings />);
  const board = await screen.findByRole('combobox', { name: 'Board' });
  expect(board).toBeInTheDocument();
  expect(errors).not.toHaveBeenCalled();
  errors.mockRestore();
});

test('clear_history_dialog_focus_and_esc', async () => {
  const user = userEvent.setup();
  render(<Settings />);
  await openSection('Privacy');
  await user.click(await screen.findByRole('button', { name: 'Clear history…' }));
  const dialog = await screen.findByRole('alertdialog');
  expect(within(dialog).getByRole('button', { name: 'Cancel' })).toHaveFocus();
  await user.keyboard('{Escape}');
  await vi.waitFor(() => expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument());
  expect(screen.getByRole('heading', { name: 'Privacy' })).toBeInTheDocument();
  expect(called('clear_history')).toHaveLength(0);
});

test('every_switch_saves', async () => {
  const user = userEvent.setup();
  render(<Settings />);
  const flip = async (name: string | RegExp, field: keyof SettingsModel) => {
    const sw = await screen.findByRole('switch', { name });
    const before = settings[field];
    await user.click(sw);
    await vi.waitFor(() => expect(lastUpdate()?.[field]).toBe(!before));
  };
  await flip('Paste board items with hotkeys', 'quickPaste');
  await flip(/Start Hikae when I sign in/, 'autostart');
  await flip(/Fetch link titles and icons/, 'fetchLinkMeta');
  await openSection('Privacy');
  await flip('Hide and delete secrets', 'hideSecrets');
  await flip('Also clean the clipboard right away', 'cleanClipboardLinks');
  await flip('Clean tracking from links', 'cleanLinks');
  await openSection('About');
  await flip(/Check for updates automatically/, 'autoCheckUpdates');
  await flip('Install updates automatically', 'autoInstallUpdates');
});
