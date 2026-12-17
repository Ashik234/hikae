import { useEffect, useState, type KeyboardEvent } from 'react';
import { listBoards, setTourSeen } from '../api';
import SettingsSelect from '../components/SettingsSelect';
import { Button } from '@/components/ui/button';
import { Switch } from '@/components/ui/switch';
import { orderedBoards, pinnedBoard } from '../lib/boards';
import type { Board, PopupPlacement, Settings, Theme } from '../types';
import { formatHotkey, hotkeyFromEvent } from './hotkey';
import type { SectionProps } from './Settings';

export const LINK_FETCH_EXPLANATION =
  'Shows the page title and icon for links you copy. The link is sent to that website; local, private and token-carrying links never are.';

export const RECOVERED_NOTICE =
  "Hikae couldn't read your old history and started a new one. The old file was kept.";

type QuickPasteKeys = Settings['quickPasteKeys'];

const QUICK_PASTE_KEYS: Array<readonly [QuickPasteKeys, string]> = [
  ['ctrlAlt', 'Ctrl+Alt+1–9'],
  ['ctrlShift', 'Ctrl+Shift+1–9'],
  ['altShift', 'Alt+Shift+1–9'],
];

const THEMES: Array<readonly [Theme, string]> = [
  ['system', 'Same as Windows'],
  ['light', 'Light'],
  ['dark', 'Dark'],
];

const PLACEMENTS: Array<readonly [PopupPlacement, string]> = [
  ['cursor', 'Near the text cursor'],
  ['remembered', 'Where I last moved it'],
];

/** Stands in for the Pinned board until the board list has loaded. */
const PINNED = 'pinned';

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
  const [tourReset, setTourReset] = useState(false);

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

  const showTour = async () => {
    try {
      await setTourSeen(false);
      setTourReset(true);
      setError(null);
    } catch (e) {
      setTourReset(false);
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
  const pinned = pinnedBoard(boards);
  // Pinned first, then the rest in their saved order.
  const quickBoards = orderedBoards(boards);
  // A board that no longer exists falls back to Pinned, as the backend does.
  const quickBoardId =
    settings.quickPasteBoard !== null && boards.some((b) => b.id === settings.quickPasteBoard)
      ? settings.quickPasteBoard
      : (pinned?.id ?? null);
  // Until the boards load there is nothing to list: show Pinned, which is what the backend uses.
  const boardOptions: Array<readonly [string, string]> =
    quickBoards.length > 0 ? quickBoards.map((b) => [String(b.id), b.name] as const) : [[PINNED, 'Pinned']];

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
        <Button
          type="button"
          variant="outline"
          size="sm"
          className={recording ? 'ring-2 ring-primary' : undefined}
          onClick={() => setRecordingKey((r) => (r === 'hotkey' ? null : 'hotkey'))}
          onKeyDown={(e) => void onRecordKey('hotkey', e)}
          onBlur={() => setRecordingKey(null)}
        >
          {recording ? 'Press a shortcut with Ctrl, Alt or Win… (Esc cancels)' : 'Change shortcut'}
        </Button>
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
          <Button
            type="button"
            variant="outline"
            size="sm"
            className={grabRecording ? 'ring-2 ring-primary' : undefined}
            onClick={() => setRecordingKey((r) => (r === 'grabHotkey' ? null : 'grabHotkey'))}
            onKeyDown={(e) => void onRecordKey('grabHotkey', e)}
            onBlur={() => setRecordingKey(null)}
          >
            {grabRecording ? 'Press a shortcut with Ctrl, Alt or Win… (Esc cancels)' : 'Change grab shortcut'}
          </Button>
          {settings.grabHotkey && (
            <Button type="button" variant="outline" size="sm" onClick={() => void turnOffGrab()}>
              Turn off
            </Button>
          )}
        </div>
      </div>

      <h3>Quick paste</h3>
      <label className="settings-row">
        <span className="settings-row-text">
          <span className="settings-label">Paste board items with hotkeys</span>
        </span>
        <Switch
          aria-label="Paste board items with hotkeys"
          checked={settings.quickPaste}
          onCheckedChange={(checked) => void run({ quickPaste: checked }).then(refreshUi)}
        />
      </label>
      <div className="settings-row">
        <label className="settings-label" htmlFor="quick-paste-board">
          Board
        </label>
        <SettingsSelect
          id="quick-paste-board"
          disabled={!settings.quickPaste}
          value={quickBoardId === null ? PINNED : String(quickBoardId)}
          options={boardOptions}
          onChange={(v) => {
            const id = Number(v);
            if (Number.isNaN(id)) return;
            void run({ quickPasteBoard: pinned && id === pinned.id ? null : id });
          }}
        />
      </div>
      <div className="settings-row">
        <label className="settings-label" htmlFor="quick-paste-keys">
          Keys
        </label>
        <SettingsSelect
          id="quick-paste-keys"
          disabled={!settings.quickPaste}
          value={settings.quickPasteKeys}
          options={QUICK_PASTE_KEYS}
          onChange={(v) => void run({ quickPasteKeys: v }).then(refreshUi)}
        />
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
        <Switch checked={settings.autostart} onCheckedChange={(checked) => void run({ autostart: checked })} />
      </label>

      <div className="settings-row">
        <label className="settings-label" htmlFor="theme">
          Theme
        </label>
        <SettingsSelect id="theme" value={settings.theme} options={THEMES} onChange={(theme) => void run({ theme })} />
      </div>

      <div className="settings-row">
        <label className="settings-label" htmlFor="popup-placement">
          Popup opens
        </label>
        <SettingsSelect
          id="popup-placement"
          value={settings.popupPlacement}
          options={PLACEMENTS}
          onChange={(popupPlacement) => {
            // Choosing the text cursor forgets the saved spot.
            void run(popupPlacement === 'cursor' ? { popupPlacement, popupPos: null } : { popupPlacement });
          }}
        />
      </div>

      <label className="settings-row">
        <span className="settings-row-text">
          <span className="settings-label">Fetch link titles and icons</span>
          <span className="settings-hint">{LINK_FETCH_EXPLANATION}</span>
        </span>
        <Switch
          checked={settings.fetchLinkMeta}
          onCheckedChange={(checked) => void run({ fetchLinkMeta: checked })}
        />
      </label>

      <div className="settings-row">
        <div className="settings-row-text">
          <span className="settings-label">Tour of Hikae</span>
          <span className="settings-hint">A short walk through the popup&apos;s controls.</span>
        </div>
        <Button type="button" variant="outline" size="sm" onClick={() => void showTour()}>
          Show the tour again
        </Button>
      </div>
      {tourReset && (
        <p className="settings-notice" role="status">
          The tour starts the next time you open Hikae.
        </p>
      )}
    </section>
  );
}
