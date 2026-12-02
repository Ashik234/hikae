import { useEffect, useState } from 'react';
import { acknowledgeWelcome, getSettings, openSettings, uiInfo, updateSettings } from '../api';
import { LINK_FETCH_EXPLANATION } from '../settings/General';
import { formatHotkey } from '../settings/hotkey';
import type { Settings, UiInfo } from '../types';
import '../styles/settings.css';

/**
 * First-run window (spec section 6.12). Toggles save as they change, so closing the
 * window (which the backend treats as "Got it") keeps what it shows.
 */
export default function Welcome() {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [ui, setUi] = useState<UiInfo | null>(null);

  useEffect(() => {
    void getSettings().then(setSettings).catch(console.error);
    void uiInfo().then(setUi).catch(console.error);
  }, []);

  const toggle = (patch: Partial<Settings>) => {
    if (!settings) return;
    const next = { ...settings, ...patch };
    setSettings(next);
    void updateSettings(next).catch(console.error);
  };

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
        <button
          type="button"
          className="settings-button primary"
          disabled={!settings}
          onClick={() =>
            settings && void acknowledgeWelcome(settings.fetchLinkMeta, settings.autostart).catch(console.error)
          }
        >
          Got it
        </button>
      </div>
    </main>
  );
}
