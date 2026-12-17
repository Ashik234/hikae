import { useEffect, useRef, useState } from 'react';
import { getVersion } from '@tauri-apps/api/app';
import { checkUpdate, installUpdate, lastUpdateResult, onUpdateChecked, openFeedback, openLicenses, openPrivacy } from '../api';
import { Button } from '@/components/ui/button';
import { Switch } from '@/components/ui/switch';
import type { UiInfo, UpdateResult } from '../types';
import { notesFor } from '../whatsNew/notes';
import type { SectionProps } from './Settings';

/** The What's new notes of the running version, when it has any. */
function WhatsNew({ version }: { version: string | null }) {
  const notes = version ? notesFor(version) : null;
  if (!notes) return null;
  return (
    <>
      <h3>What&apos;s new in this version</h3>
      <ul className="settings-notes">
        {notes.changes.map((c) => (
          <li key={c.title}>
            <strong>{c.title}.</strong> {c.text}
          </li>
        ))}
      </ul>
      {notes.fixes && <p className="settings-hint">Also fixed: {notes.fixes}</p>}
    </>
  );
}

export const OCR_HINT = 'Add a language with OCR support in Settings → Time & language → Language';

function statusText(s: UpdateResult): string {
  switch (s.kind) {
    case 'idle':
      return '';
    case 'checking':
      return 'Checking for updates…';
    case 'upToDate':
      return 'Hikae is up to date.';
    case 'available':
    case 'installFailed':
      return `Hikae ${s.version} is available.`;
    case 'installing':
      return `Installing Hikae ${s.version}. Hikae will restart.`;
    case 'notConfigured':
    case 'error':
      return s.message;
  }
}

export default function About({
  ui,
  settings,
  save,
}: {
  ui: UiInfo | null;
  settings: SectionProps['settings'] | null;
  save: SectionProps['save'];
}) {
  const [saveError, setSaveError] = useState<string | null>(null);
  const [feedbackError, setFeedbackError] = useState(false);
  const sendFeedback = async (kind: 'bug' | 'idea') => {
    try {
      await openFeedback(kind);
      setFeedbackError(false);
    } catch {
      setFeedbackError(true);
    }
  };
  const auto = settings?.autoInstallUpdates ?? true;
  // The check outlives renders; read the setting as it is when the check resolves, not at click time.
  const autoRef = useRef(auto);
  autoRef.current = auto;
  const autoCheck = settings?.autoCheckUpdates ?? true;
  const setAutoCheck = async (autoCheckUpdates: boolean) => {
    try {
      await save({ autoCheckUpdates });
      setSaveError(null);
    } catch (e) {
      setSaveError(String(e));
    }
  };
  const setAuto = async (autoInstallUpdates: boolean) => {
    try {
      await save({ autoInstallUpdates });
      setSaveError(null);
    } catch (e) {
      setSaveError(String(e));
    }
  };

  const [version, setVersion] = useState<string | null>(null);
  useEffect(() => {
    void getVersion().then(setVersion).catch(console.error);
  }, []);

  const [status, setStatus] = useState<UpdateResult>({ kind: 'idle' });
  const [installError, setInstallError] = useState<string | null>(null);
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    // Subscribe first, then read the stored result, so a check finishing in between is not lost.
    void onUpdateChecked((r) => setStatus(r))
      .then((un) => (cancelled ? un() : (unlisten = un)))
      .then(() => lastUpdateResult())
      .then((r) => {
        if (!cancelled && r) setStatus((cur) => (cur.kind === 'idle' ? r : cur));
      })
      .catch(console.error);
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  // With automatic installs on, a found update installs right away; off, it only shows up.
  const check = async () => {
    setInstallError(null);
    setStatus({ kind: 'checking' });
    let info;
    try {
      info = await checkUpdate();
    } catch (e) {
      setStatus({ kind: 'error', message: String(e) });
      return;
    }
    if (!info) setStatus({ kind: 'upToDate' });
    else if (autoRef.current) await install(info.version);
    else setStatus({ kind: 'available', version: info.version });
  };
  // Also the retry after a failed install.
  const install = async (version: string) => {
    setInstallError(null);
    setStatus({ kind: 'installing', version });
    try {
      await installUpdate();
    } catch (e) {
      // Stay on "available" so the user can try again.
      setStatus({ kind: 'available', version });
      setInstallError(String(e));
    }
  };

  // A failure published by the backend (a tray-started install) shows like one from the button.
  const shownError = installError ?? (status.kind === 'installFailed' ? status.message : null);

  return (
    <section className="settings-section" aria-labelledby="about-title">
      <h2 id="about-title">About</h2>
      <p>
        <strong>Hikae</strong> {version && <span className="settings-hint">version {version}</span>}
      </p>
      <p className="settings-hint">A copy kept for later.</p>
      <WhatsNew version={version} />

      <h3>Updates</h3>
      <p>
        <Button
          type="button"
          variant="link"
          className="h-auto p-0"
          disabled={!settings || status.kind === 'checking' || status.kind === 'installing'}
          onClick={() => void check()}
        >
          Check for updates
        </Button>
      </p>
      <label className="settings-row">
        <span className="settings-row-text">
          <span className="settings-label">Check for updates automatically</span>
          <span className="settings-hint">Every 6 hours. Hikae only asks GitHub for the latest version number.</span>
        </span>
        <Switch checked={autoCheck} disabled={!settings} onCheckedChange={(checked) => void setAutoCheck(checked)} />
      </label>
      <label className="settings-row">
        <span className="settings-row-text">
          <span className="settings-label">Install updates automatically</span>
        </span>
        <Switch checked={auto} disabled={!settings} onCheckedChange={(checked) => void setAuto(checked)} />
      </label>
      {saveError && (
        <p className="settings-error" role="alert">
          {saveError}
        </p>
      )}
      <p className="settings-hint" role="status">
        {statusText(status)}
      </p>
      {shownError && (
        <p className="settings-error" role="alert">
          {shownError}
        </p>
      )}
      {(status.kind === 'available' || status.kind === 'installFailed') && (
        <p>
          <Button type="button" variant="link" className="h-auto p-0" onClick={() => void install(status.version)}>
            Install and restart
          </Button>
        </p>
      )}

      <h3>Feedback</h3>
      <p className="settings-hint">
        Opens GitHub in your browser with your Hikae and Windows versions filled in. Nothing from your history is sent.
      </p>
      <div className="settings-button-row">
        <Button type="button" variant="outline" size="sm" onClick={() => void sendFeedback('bug')}>
          Report a bug
        </Button>
        <Button type="button" variant="outline" size="sm" onClick={() => void sendFeedback('idea')}>
          Suggest an idea
        </Button>
      </div>
      {feedbackError && (
        <p className="settings-error" role="alert">
          Couldn&apos;t open the browser.
        </p>
      )}

      <h3>Text in images</h3>
      {ui && (
        <p className="settings-hint">
          {ui.ocrAvailable
            ? 'Available: text in copied images is searchable.'
            : `Not available on this PC. ${OCR_HINT}.`}
        </p>
      )}

      <h3>Privacy</h3>
      <Button
        type="button"
        variant="link"
        className="h-auto p-0"
        onClick={() => void openPrivacy().catch(console.error)}
      >
        How Hikae handles your data
      </Button>

      <h3>Licenses</h3>
      <Button
        type="button"
        variant="link"
        className="h-auto p-0"
        onClick={() => void openLicenses().catch(console.error)}
      >
        Third-party licenses
      </Button>
    </section>
  );
}
