import { Suspense, lazy, useEffect } from 'react';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
import { getSettings, onHistoryChanged, onPopupShown, onSettingsChanged, uiInfo } from './api';
import Popup from './popup/Popup';
import { TooltipProvider } from '@/components/ui/tooltip';
import { HINT_DELAY_MS } from '@/components/Hint';
import { usePopupStore } from './store';
import type { Settings as SettingsModel } from './types';

const Settings = lazy(() => import('./settings/Settings'));
const Welcome = lazy(() => import('./welcome/Welcome'));

function applyTheme(theme: SettingsModel['theme']) {
  const root = document.documentElement;
  if (theme === 'system') root.removeAttribute('data-theme');
  else root.setAttribute('data-theme', theme);
}

async function applyUiInfo(label: string) {
  const info = await uiInfo();
  const root = document.documentElement;
  root.style.setProperty('--accent', info.accent);
  // Only the popup has a Mica/Acrylic backdrop; Settings and Welcome stay opaque.
  if (label === 'popup') root.setAttribute('data-backdrop', info.backdrop);
}

function useAppearance(label: string) {
  useEffect(() => {
    let cancelled = false;
    const unlisteners: Array<() => void> = [];
    void applyUiInfo(label).catch(console.error);
    void getSettings().then((s) => applyTheme(s.theme)).catch(console.error);
    void onSettingsChanged((s) => applyTheme(s.theme)).then((un) =>
      cancelled ? un() : unlisteners.push(un),
    );
    return () => {
      cancelled = true;
      unlisteners.forEach((un) => un());
    };
  }, [label]);
}

function usePopupSync() {
  useEffect(() => {
    let cancelled = false;
    const unlisteners: Array<() => void> = [];
    const keep = (p: Promise<() => void>) =>
      void p.then((un) => (cancelled ? un() : unlisteners.push(un)));
    const refresh = () => void usePopupStore.getState().refresh().catch(console.error);
    let timer: ReturnType<typeof setTimeout> | undefined;
    keep(
      onPopupShown(() => {
        usePopupStore.getState().reset();
        refresh();
      }),
    );
    keep(
      onHistoryChanged(() => {
        clearTimeout(timer);
        timer = setTimeout(refresh, 50);
      }),
    );
    refresh();
    return () => {
      cancelled = true;
      clearTimeout(timer);
      unlisteners.forEach((un) => un());
    };
  }, []);
}

function PopupWindow() {
  usePopupSync();
  return <Popup />;
}

export default function App() {
  const label = getCurrentWebviewWindow().label;
  useAppearance(label);
  let screen = null;
  switch (label) {
    case 'popup':
      screen = <PopupWindow />;
      break;
    case 'settings':
      screen = <Settings />;
      break;
    case 'welcome':
      screen = <Welcome />;
      break;
  }
  return (
    <TooltipProvider delayDuration={HINT_DELAY_MS}>
      <Suspense fallback={null}>{screen}</Suspense>
    </TooltipProvider>
  );
}
