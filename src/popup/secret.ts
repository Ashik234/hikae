import { useEffect } from 'react';
import { onPopupHidden } from '../api';
import { usePopupStore } from '../store';
import type { SecretKind } from '../types';

export const SECRET_MASK = '••••••••••';

export const SECRET_LABELS: Record<SecretKind, string> = {
  apiKey: '🔒 API key',
  token: '🔒 Token',
  card: '🔒 Card number',
  privateKey: '🔒 Private key',
};

const MINUTE_MS = 60_000;

/** Whole minutes until `expiresAt`, rounded up, never less than 1. */
export function minutesLeft(expiresAt: number, now: number): number {
  return Math.max(1, Math.ceil((expiresAt - now) / MINUTE_MS));
}

const remask = () => usePopupStore.setState({ revealedId: null, originalShownId: null });

/**
 * While the popup is visible, bumps the store clock once a minute so "deletes in N min" stays
 * current. No interval exists while it is hidden, and hiding re-masks any revealed secret: on
 * the backend's `popup-hidden` event, and again on `visibilitychange` as a fallback.
 */
export function useMinuteClock(): void {
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void onPopupHidden(remask).then((un) => (cancelled ? un() : (unlisten = un)));
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    let timer: ReturnType<typeof setInterval> | undefined;
    const stop = () => {
      if (timer !== undefined) clearInterval(timer);
      timer = undefined;
    };
    const sync = () => {
      stop();
      if (document.visibilityState === 'visible') {
        usePopupStore.getState().tick();
        timer = setInterval(() => usePopupStore.getState().tick(), MINUTE_MS);
      } else {
        remask();
      }
    };
    sync();
    document.addEventListener('visibilitychange', sync);
    return () => {
      document.removeEventListener('visibilitychange', sync);
      stop();
    };
  }, []);
}
