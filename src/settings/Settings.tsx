import { useCallback, useEffect, useRef, useState } from 'react';
import { getSettings, onSettingsChanged, onSettingsSection, onUpdateAvailable, uiInfo, updateSettings } from '../api';
import type { Settings as SettingsModel, UiInfo } from '../types';
import About from './About';
import Boards from './Boards';
import General from './General';
import Privacy from './Privacy';
import '../styles/settings.css';

const SECTIONS = [
  { id: 'general', label: 'General' },
  { id: 'privacy', label: 'Privacy' },
  { id: 'boards', label: 'Boards' },
  { id: 'about', label: 'About' },
] as const;

type SectionId = (typeof SECTIONS)[number]['id'];

const isSection = (s: string): s is SectionId => SECTIONS.some((x) => x.id === s);

/** The tray opens the window on a section via the URL hash (e.g. `#about`). */
function initialSection(): SectionId {
  const hash = window.location.hash.slice(1);
  return isSection(hash) ? hash : 'general';
}

export interface SectionProps {
  settings: SettingsModel;
  ui: UiInfo | null;
  /** Saves `patch` over the current settings; rejects with the backend's error text. */
  save: (patch: Partial<SettingsModel>) => Promise<void>;
  refreshUi: () => Promise<void>;
}

export default function Settings() {
  const [section, setSection] = useState<SectionId>(initialSection);
  const [settings, setSettings] = useState<SettingsModel | null>(null);
  const [ui, setUi] = useState<UiInfo | null>(null);
  const current = useRef<SettingsModel | null>(null);

  const accept = useCallback((s: SettingsModel) => {
    current.current = s;
    setSettings(s);
  }, []);

  const refreshUi = useCallback(async () => {
    try {
      setUi(await uiInfo());
    } catch (e) {
      console.error(e);
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    const unlisteners: Array<() => void> = [];
    const keep = (p: Promise<() => void>) =>
      void p.then((un) => (cancelled ? un() : unlisteners.push(un))).catch(console.error);
    void getSettings()
      .then((s) => !cancelled && accept(s))
      .catch(console.error);
    void refreshUi();
    keep(onSettingsChanged(accept));
    keep(onUpdateAvailable(() => void refreshUi()));
    keep(onSettingsSection((s) => isSection(s) && setSection(s)));
    return () => {
      cancelled = true;
      unlisteners.forEach((un) => un());
    };
  }, [accept, refreshUi]);

  const save = useCallback(
    async (patch: Partial<SettingsModel>) => {
      if (!current.current) return;
      accept(await updateSettings({ ...current.current, ...patch }));
    },
    [accept],
  );

  const props = settings ? { settings, ui, save, refreshUi } : null;

  return (
    <div className="settings">
      <nav className="settings-nav" aria-label="Sections">
        <h1 className="settings-title">Settings</h1>
        {SECTIONS.map((s) => (
          <button
            key={s.id}
            type="button"
            className="settings-nav-item"
            aria-current={section === s.id ? 'page' : undefined}
            onClick={() => setSection(s.id)}
          >
            {s.label}
          </button>
        ))}
      </nav>
      <main className="settings-main">
        {props && section === 'general' && <General {...props} />}
        {props && section === 'privacy' && <Privacy {...props} />}
        {section === 'boards' && <Boards />}
        {section === 'about' && <About ui={ui} />}
      </main>
    </div>
  );
}
