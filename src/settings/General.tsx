import { useEffect, useState, type KeyboardEvent } from 'react';
import { listBoards } from '../api';
import type { Board, PopupPlacement, Settings, Theme } from '../types';
import { formatHotkey, hotkeyFromEvent } from './hotkey';
import type { SectionProps } from './Settings';

export const LINK_FETCH_EXPLANATION =
  'Shows the page title and icon for links you copy. The link is sent to that website; local, private and token-carrying links never are.';

export const RECOVERED_NOTICE =
  "Hikae couldn't read your old history and started a new one. The old file was kept.";

type QuickPasteKeys = Settings['quickPasteKeys'];

const QUICK_PASTE_KEYS: [QuickPasteKeys, string][] = [
  ['ctrlAlt', 'Ctrl+Alt+1–9'],
  ['ctrlShift', 'Ctrl+Shift+1–9'],
  ['altShift', 'Alt+Shift+1–9'],
];

function Notices({ settings, ui }: Pick<SectionProps, 'settings' | 'ui'>) {
  if (!ui) return null;
  const notices: string[] = [];
  if (ui.storeRecovered) notices.push(RECOVERED_NOTICE);
  if (ui.updateVersion) notices.push(`Hikae ${ui.updateVersion} is available. Open About to install it.`);
  if (!ui.hotkey) {
    notices.push('No shortcut could be registered: other apps are using it. Pick a different one below.');
  } else if (ui.hotkeyFellBack) {
    notices.push(
      `${formatHotkey(settings.hotkey)} is in use by another app, so Hikae uses ${formatHotkey(ui.hotkey)} instead.`,
    );
  }
  return (
    <>
      {notices.map((n) => (
        <p key={n} className="settings-notice" role="status">
          {n}
        </p>
      ))}
    </>
  );
}

const hotkeyParts = (h: string) =>
  h
    .toLowerCase()
    .split('+')
    .map((p) => p.trim())
    .sort()
    .join('+');

function sameHotkey(a: string, b: string | null) {
  return b !== null && hotkeyParts(a) === hotkeyParts(b);
}

export default function General({ settings, ui, save, refreshUi }: SectionProps) {
  const [recordingKey, setRecordingKey] = useState<'hotkey' | 'grabHotkey' | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [boards, setBoards] = useState<Board[]>([]);

  useEffect(() => {
    let live = true;
    listBoards()
      .then((b) => live && setBoards(b))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, []);

  const run = async (patch: Parameters<SectionProps['save']>[0]) => {
    try {
      await save(patch);
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  };

  const onRecordKey = async (field: 'hotkey' | 'grabHotkey', e: KeyboardEvent<HTMLButtonElement>) => {
    if (recordingKey !== field) return;
    const plain = !e.ctrlKey && !e.altKey && !e.metaKey;
    if (plain && e.key === 'Tab') {
      // Keyboard users leave the field with (Shift+)Tab: stop recording, let focus move.
      setRecordingKey(null);
      return;
    }
    e.preventDefault();
    e.stopPropagation();
    if (plain && e.key === 'Escape') {
      setRecordingKey(null);
      return;
    }
    const hotkey = hotkeyFromEvent(e);
    if (!hotkey) return;
    setRecordingKey(null);
    await run({ [field]: hotkey });
    await refreshUi();
  };

  const turnOffGrab = async () => {
    await run({ grabHotkey: '' });
    await refreshUi();
  };

  const active = ui?.hotkey ?? null;
  const recording = recordingKey === 'hotkey';
  const grabRecording = recordingKey === 'grabHotkey';
  const grabActive = ui?.grabHotkey ?? null;
  const quickTaken = ui?.quickPasteTaken ?? [];
  const pinned = boards.find((b) => b.isSystem);
  // Pinned first, then the rest in their saved order.
  const quickBoards = [...boards].sort((a, b) => Number(b.isSystem) - Number(a.isSystem) || a.position - b.position);
  // A board that no longer exists falls back to Pinned, as the backend does.
  const quickBoardId =
    settings.quickPasteBoard !== null && boards.some((b) => b.id === settings.quickPasteBoard)
      ? settings.quickPasteBoard
      : (pinned?.id ?? null);

  return (
    <section className="settings-section" aria-labelledby="general-title">
      <h2 id="general-title">General</h2>
      <Notices settings={settings} ui={ui} />
      {error && (
        <p className="settings-error" role="alert">
          {error}
        </p>
      )}

      <div className="settings-row">
        <div className="settings-row-text">
          <span className="settings-label">Shortcut</span>
          <span className="settings-hint">
            {active ? (
              <>
                Opens Hikae: <kbd>{formatHotkey(active)}</kbd>
                {ui?.hotkeyFellBack && ' (fallback)'}
              </>
            ) : (
              'No shortcut is active.'
            )}
          </span>
        </div>
        <button
          type="button"
          className={recording ? 'settings-button recording' : 'settings-button'}
          onClick={() => setRecordingKey((r) => (r === 'hotkey' ? null : 'hotkey'))}
          onKeyDown={(e) => void onRecordKey('hotkey', e)}
          onBlur={() => setRecordingKey(null)}
        >
          {recording ? 'Press a shortcut with Ctrl, Alt or Win… (Esc cancels)' : 'Change shortcut'}
        </button>
      </div>

      <div className="settings-row">
        <div className="settings-row-text">
          <span className="settings-label">Grab text shortcut</span>
          <span className="settings-hint">
            {grabActive ? (
              <>
                Copies text from anywhere on the screen: <kbd>{formatHotkey(grabActive)}</kbd>
              </>
            ) : settings.grabHotkey && ui ? (
              sameHotkey(settings.grabHotkey, ui.hotkey) ? (
                'Same as the Hikae shortcut. Choose another.'
              ) : (
                `${formatHotkey(settings.grabHotkey)} is in use by another app. Choose another.`
              )
            ) : (
              'Off.'
            )}
          </span>
        </div>
        <div className="settings-actions">
          <button
            type="button"
            className={grabRecording ? 'settings-button recording' : 'settings-button'}
            onClick={() => setRecordingKey((r) => (r === 'grabHotkey' ? null : 'grabHotkey'))}
            onKeyDown={(e) => void onRecordKey('grabHotkey', e)}
            onBlur={() => setRecordingKey(null)}
          >
            {grabRecording ? 'Press a shortcut with Ctrl, Alt or Win… (Esc cancels)' : 'Change grab shortcut'}
          </button>
          {settings.grabHotkey && (
            <button type="button" className="settings-button" onClick={() => void turnOffGrab()}>
              Turn off
            </button>
          )}
        </div>
      </div>

      <h3>Quick paste</h3>
      <label className="settings-row">
        <span className="settings-row-text">
          <span className="settings-label">Paste board items with hotkeys</span>
        </span>
        <input
          type="checkbox"
          className="settings-switch"
          aria-label="Paste board items with hotkeys"
          checked={settings.quickPaste}
          onChange={(e) => void run({ quickPaste: e.target.checked }).then(refreshUi)}
        />
      </label>
      <div className="settings-row">
        <label className="settings-label" htmlFor="quick-paste-board">
          Board
        </label>
        <select
          id="quick-paste-board"
          className="settings-select"
          disabled={!settings.quickPaste}
          value={quickBoardId ?? ''}
          onChange={(e) => {
            const id = Number(e.target.value);
            void run({ quickPasteBoard: pinned && id === pinned.id ? null : id });
          }}
        >
          {quickBoards.map((b) => (
            <option key={b.id} value={b.id}>
              {b.name}
            </option>
          ))}
        </select>
      </div>
      <div className="settings-row">
        <label className="settings-label" htmlFor="quick-paste-keys">
          Keys
        </label>
        <select
          id="quick-paste-keys"
          className="settings-select"
          disabled={!settings.quickPaste}
          value={settings.quickPasteKeys}
          onChange={(e) => void run({ quickPasteKeys: e.target.value as QuickPasteKeys }).then(refreshUi)}
        >
          {QUICK_PASTE_KEYS.map(([value, label]) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </select>
      </div>
      {quickTaken.length > 0 && (
        <p className="settings-hint" role="status">
          Some keys are used by another app: {quickTaken.map(formatHotkey).join(', ')}
        </p>
      )}

      <label className="settings-row">
        <span className="settings-row-text">
          <span className="settings-label">Start Hikae when I sign in</span>
        </span>
        <input
          type="checkbox"
          className="settings-switch"
          checked={settings.autostart}
          onChange={(e) => void run({ autostart: e.target.checked })}
        />
      </label>

      <div className="settings-row">
        <label className="settings-label" htmlFor="theme">
          Theme
        </label>
        <select
          id="theme"
          className="settings-select"
          value={settings.theme}
          onChange={(e) => void run({ theme: e.target.value as Theme })}
        >
          <option value="system">Same as Windows</option>
          <option value="light">Light</option>
          <option value="dark">Dark</option>
        </select>
      </div>

      <div className="settings-row">
        <label className="settings-label" htmlFor="popup-placement">
          Popup opens
        </label>
        <select
          id="popup-placement"
          className="settings-select"
          value={settings.popupPlacement}
          onChange={(e) => {
            const popupPlacement = e.target.value as PopupPlacement;
            // Choosing the text cursor forgets the saved spot.
            void run(popupPlacement === 'cursor' ? { popupPlacement, popupPos: null } : { popupPlacement });
          }}
        >
          <option value="cursor">Near the text cursor</option>
          <option value="remembered">Where I last moved it</option>
        </select>
      </div>

      <label className="settings-row">
        <span className="settings-row-text">
          <span className="settings-label">Fetch link titles and icons</span>
          <span className="settings-hint">{LINK_FETCH_EXPLANATION}</span>
        </span>
        <input
          type="checkbox"
          className="settings-switch"
          checked={settings.fetchLinkMeta}
          onChange={(e) => void run({ fetchLinkMeta: e.target.checked })}
        />
      </label>
    </section>
  );
}
