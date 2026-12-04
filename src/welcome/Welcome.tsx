import { useCallback, useEffect, useRef, useState } from 'react';
import {
  acknowledgeWelcome,
  getSettings,
  NOT_SAVED,
  NOT_SAVED_NOTICE,
  onSettingsChanged,
  openSettings,
  uiInfo,
  updateSettings,
} from '../api';
import { LINK_FETCH_EXPLANATION } from '../settings/General';
import { formatHotkey } from '../settings/hotkey';
import type { Settings, UiInfo } from '../types';
import '../styles/settings.css';

/**
 * First-run window (spec section 6.12). Toggles save as they change, so closing the
 * window (which the backend treats as "Got it") keeps what it shows. Saves are merged
 * over the latest settings (the Settings window may change them meanwhile) and run one
 * at a time, in order.
 */
export default function Welcome() {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [ui, setUi] = useState<UiInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notSaved, setNotSaved] = useState(false);
  const current = useRef<Settings | null>(null);
  const queue = useRef<Promise<void>>(Promise.resolve());

  const accept = useCallback((s: Settings) => {
    current.current = s;
    setSettings(s);
  }, []);

  const refreshUi = useCallback(() => void uiInfo().then(setUi).catch(console.error), []);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void getSettings()
      .then((s) => !cancelled && accept(s))
      .catch(console.error);
    refreshUi();
    void onSettingsChanged((s) => {
      accept(s);
      refreshUi();
    })
      .then((un) => (cancelled ? un() : (unlisten = un)))
      .catch(console.error);
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [accept, refreshUi]);

  /** Runs `job` after every earlier save has finished. */
  const enqueue = (job: () => Promise<void>) => {
    queue.current = queue.current.then(job);
    return queue.current;
  };

  const toggle = (patch: Partial<Settings>) => {
    if (!current.current) return;
    setSettings({ ...current.current, ...patch });
    void enqueue(async () => {
      if (!current.current) return;
      const next = { ...current.current, ...patch };
      try {
        accept(await updateSettings(next));
        setError(null);
      } catch (e) {
        if (e === NOT_SAVED) {
          // Applied in memory but not written: keep the value and say so.
          accept(next);
          setError(null);
          setNotSaved(true);
          return;
        }
        setError(String(e));
        if (current.current) setSettings(current.current);
      }
    });
  };

  const acknowledge = () =>
    void enqueue(async () => {
      const s = current.current;
      if (!s) return;
      try {
        await acknowledgeWelcome(s.fetchLinkMeta, s.autostart);
      } catch (e) {
        setError(String(e));
      }
    });

  return (
    <main className="welcome">
      <h1 className="welcome-title">Welcome to Hikae</h1>
      <p className="welcome-lead">
        Hikae keeps what you copy and lives in the tray. Open your history with{' '}
        {ui?.hotkey ? <kbd>{formatHotkey(ui.hotkey)}</kbd> : 'a shortcut you choose in Settings'}.{' '}
        <button type="button" className="settings-link" onClick={() => void openSettings().catch(console.error)}>
          Change
        </button>
      </p>
      {ui?.hotkeyFellBack && settings && (
        <p className="settings-notice" role="status">
          {formatHotkey(settings.hotkey)} is in use by another app, so Hikae uses this one instead.
        </p>
      )}
      {ui && !ui.hotkey && (
        <p className="settings-notice" role="status">
          No shortcut could be registered. Pick one in Settings.
        </p>
      )}
      {notSaved && (
        <p className="settings-notice" role="status">
          {NOT_SAVED_NOTICE}
        </p>
      )}
      {error && (
        <p className="settings-error" role="alert">
          {error}
        </p>
      )}

      {settings && (
        <>
          <label className="settings-row">
            <span className="settings-row-text">
              <span className="settings-label">Fetch link titles and icons</span>
              <span className="settings-hint">{LINK_FETCH_EXPLANATION}</span>
            </span>
            <input
              type="checkbox"
              className="settings-switch"
              checked={settings.fetchLinkMeta}
              onChange={(e) => toggle({ fetchLinkMeta: e.target.checked })}
            />
          </label>
          <label className="settings-row">
            <span className="settings-row-text">
              <span className="settings-label">Start Hikae when I sign in</span>
            </span>
            <input
              type="checkbox"
              className="settings-switch"
              checked={settings.autostart}
              onChange={(e) => toggle({ autostart: e.target.checked })}
            />
          </label>
        </>
      )}

      <div className="welcome-actions">
        <button type="button" className="settings-button primary" disabled={!settings} onClick={acknowledge}>
          Got it
        </button>
      </div>
    </main>
  );
}
