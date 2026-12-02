import { useEffect, useState } from 'react';
import { getVersion } from '@tauri-apps/api/app';
import { checkUpdate, installUpdate, onUpdateChecked, openLicenses } from '../api';
import type { UiInfo } from '../types';

export const OCR_HINT = 'Add a language with OCR support in Settings → Time & language → Language';

type UpdateStatus =
  | { kind: 'idle' }
  | { kind: 'checking' }
  | { kind: 'upToDate' }
  | { kind: 'available'; version: string }
  | { kind: 'installing' }
  | { kind: 'error'; message: string };

function outcomeStatus(version: string | null, error: string | null): UpdateStatus {
  if (error) return { kind: 'error', message: error };
  return version ? { kind: 'available', version } : { kind: 'upToDate' };
}

function statusText(s: UpdateStatus): string {
  switch (s.kind) {
    case 'idle':
      return '';
    case 'checking':
      return 'Checking for updates…';
    case 'upToDate':
      return 'Hikae is up to date.';
    case 'available':
      return `Hikae ${s.version} is available.`;
    case 'installing':
      return 'Downloading the update…';
    case 'error':
      return s.message;
  }
}

export default function About({ ui }: { ui: UiInfo | null }) {
  const [version, setVersion] = useState<string | null>(null);
  useEffect(() => {
    void getVersion().then(setVersion).catch(console.error);
  }, []);

  const [status, setStatus] = useState<UpdateStatus>(
    ui?.updateVersion ? { kind: 'available', version: ui.updateVersion } : { kind: 'idle' },
  );
  useEffect(() => {
    if (ui?.updateVersion) setStatus({ kind: 'available', version: ui.updateVersion });
  }, [ui?.updateVersion]);
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void onUpdateChecked((o) => setStatus(outcomeStatus(o.info?.version ?? null, o.error)))
      .then((un) => (cancelled ? un() : (unlisten = un)))
      .catch(console.error);
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  const check = async () => {
    setStatus({ kind: 'checking' });
    try {
      const info = await checkUpdate();
      setStatus(outcomeStatus(info?.version ?? null, null));
    } catch (e) {
      setStatus(outcomeStatus(null, String(e)));
    }
  };
  const install = async () => {
    setStatus({ kind: 'installing' });
    try {
      await installUpdate();
    } catch (e) {
      setStatus(outcomeStatus(null, String(e)));
    }
  };

  return (
    <section className="settings-section" aria-labelledby="about-title">
      <h2 id="about-title">About</h2>
      <p>
        <strong>Hikae</strong> {version && <span className="settings-hint">version {version}</span>}
      </p>
      <p className="settings-hint">A copy kept for later.</p>

      <h3>Updates</h3>
      <p>
        <button
          type="button"
          className="settings-link"
          disabled={status.kind === 'checking' || status.kind === 'installing'}
          onClick={() => void check()}
        >
          Check for updates
        </button>
      </p>
      <p className="settings-hint" role="status">
        {statusText(status)}
      </p>
      {status.kind === 'available' && (
        <p>
          <button type="button" className="settings-link" onClick={() => void install()}>
            Install and restart
          </button>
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

      <h3>Licenses</h3>
      <button type="button" className="settings-link" onClick={() => void openLicenses().catch(console.error)}>
        Third-party licenses
      </button>
    </section>
  );
}
