import { useEffect, useState } from 'react';
import { getVersion } from '@tauri-apps/api/app';
import { openLicenses } from '../api';
import type { UiInfo } from '../types';

export const OCR_HINT = 'Add a language with OCR support in Settings → Time & language → Language';

export default function About({ ui }: { ui: UiInfo | null }) {
  const [version, setVersion] = useState<string | null>(null);
  useEffect(() => {
    void getVersion().then(setVersion).catch(console.error);
  }, []);

  return (
    <section className="settings-section" aria-labelledby="about-title">
      <h2 id="about-title">About</h2>
      <p>
        <strong>Hikae</strong> {version && <span className="settings-hint">version {version}</span>}
      </p>
      <p className="settings-hint">A copy kept for later.</p>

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
