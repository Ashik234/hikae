import { useEffect, useState, type FormEvent } from 'react';
import { clearHistory, onPauseChanged, pauseStatus, setPause } from '../api';
import type { PauseInfo, Settings } from '../types';
import Confirm from '../components/Confirm';
import SettingsSelect from '../components/SettingsSelect';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Switch } from '@/components/ui/switch';
import type { SectionProps } from './Settings';

const FOREVER = 'forever';
const ITEM_LIMITS = [200, 500, 1000, 5000, 10000];
const AGE_LIMITS: Array<[number, string]> = [
  [1, '1 day'],
  [7, '7 days'],
  [30, '30 days'],
  [90, '90 days'],
  [365, '1 year'],
];

const SECRET_TTLS: Array<[number, string]> = [
  [1, '1 minute'],
  [5, '5 minutes'],
  [10, '10 minutes'],
  [30, '30 minutes'],
  [60, '1 hour'],
];

/** `C:\Apps\Slack` / `Slack` → `slack.exe`; matching is by lower-case file name. */
export function normalizeApp(input: string): string {
  const name = (input.trim().split(/[\\/]/).pop() ?? '').toLowerCase();
  if (!name) return '';
  return /\.[a-z0-9]+$/.test(name) ? name : `${name}.exe`;
}

const toLimit = (value: string): number | null => (value === FOREVER ? null : Number(value));

function pauseText(info: PauseInfo | null): string {
  if (!info?.paused) return 'On: every copy is saved to your history.';
  if (info.until === null) return 'Paused until you resume. New copies are not saved.';
  const time = new Date(info.until).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  return `Paused until ${time}. New copies are not saved.`;
}

function usePause() {
  const [info, setInfo] = useState<PauseInfo | null>(null);
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void pauseStatus()
      .then((p) => !cancelled && setInfo(p))
      .catch(console.error);
    void onPauseChanged(setInfo)
      .then((un) => (cancelled ? un() : (unlisten = un)))
      .catch(console.error);
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);
  const change = async (minutes: number | null) => {
    await setPause(minutes);
    setInfo(await pauseStatus());
  };
  return [info, change] as const;
}

export default function Privacy({ settings, save }: SectionProps) {
  const [draft, setDraft] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [cleared, setCleared] = useState<string | null>(null);
  const [pause, changePause] = usePause();

  const run = async (patch: Partial<Settings>) => {
    try {
      await save(patch);
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  };

  const add = (e: FormEvent) => {
    e.preventDefault();
    const app = normalizeApp(draft);
    if (!app) return;
    setDraft('');
    if (settings.ignoreApps.some((a) => a.toLowerCase() === app)) return;
    void run({ ignoreApps: [...settings.ignoreApps, app] });
  };

  const remove = (app: string) => void run({ ignoreApps: settings.ignoreApps.filter((a) => a !== app) });

  const clear = async () => {
    setConfirming(false);
    try {
      const n = await clearHistory();
      setCleared(`Removed ${n} ${n === 1 ? 'item' : 'items'}.`);
    } catch (e) {
      setError(String(e));
    }
  };

  const itemLimits =
    settings.maxItems === null || ITEM_LIMITS.includes(settings.maxItems)
      ? ITEM_LIMITS
      : [...ITEM_LIMITS, settings.maxItems].sort((a, b) => a - b);
  const ageLimits =
    settings.maxAgeDays === null || AGE_LIMITS.some(([d]) => d === settings.maxAgeDays)
      ? AGE_LIMITS
      : [...AGE_LIMITS, [settings.maxAgeDays, `${settings.maxAgeDays} days`] as [number, string]].sort(
          (a, b) => a[0] - b[0],
        );

  // A value from a hand-edited settings file is kept selectable rather than silently changed.
  const secretTtls =
    settings.secretTtlMinutes === null || SECRET_TTLS.some(([m]) => m === settings.secretTtlMinutes)
      ? SECRET_TTLS
      : [...SECRET_TTLS, [settings.secretTtlMinutes, `${settings.secretTtlMinutes} minutes`] as [number, string]].sort(
          (a, b) => a[0] - b[0],
        );

  return (
    <section className="settings-section" aria-labelledby="privacy-title">
      <h2 id="privacy-title">Privacy</h2>
      {error && (
        <p className="settings-error" role="alert">
          {error}
        </p>
      )}

      <h3>Ignored apps</h3>
      <p className="settings-hint">Copies made in these apps are never recorded.</p>
      <ul className="settings-list">
        {settings.ignoreApps.map((app) => (
          <li key={app} className="settings-list-row">
            <span>{app}</span>
            <Button
              type="button"
              variant="outline"
              size="sm"
              aria-label={`Remove ${app}`}
              onClick={() => remove(app)}
            >
              Remove
            </Button>
          </li>
        ))}
      </ul>
      <form className="settings-inline-form" onSubmit={add}>
        <Input
          className="h-8 flex-1 text-sm md:text-sm"
          aria-label="App to ignore"
          placeholder="app.exe"
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
        />
        <Button type="submit" variant="outline" disabled={!draft.trim()}>
          Add
        </Button>
      </form>

      <h3>Pause recording</h3>
      <p className="settings-hint" role="status">
        {pauseText(pause)}
      </p>
      <div className="settings-button-row">
        <Button type="button" variant="outline" onClick={() => void changePause(5)}>
          Pause 5 min
        </Button>
        <Button type="button" variant="outline" onClick={() => void changePause(60)}>
          Pause 1 hour
        </Button>
        <Button type="button" variant="outline" onClick={() => void changePause(null)}>
          Pause until resumed
        </Button>
        {pause?.paused && (
          <Button type="button" variant="outline" onClick={() => void changePause(0)}>
            Resume
          </Button>
        )}
      </div>

      <h3>Secrets</h3>
      <label className="settings-row">
        <span className="settings-row-text">
          <span className="settings-label">Hide and delete secrets</span>
          <span className="settings-hint">
            API keys, tokens and card numbers are masked and removed after a while. Pasting works until then.
          </span>
        </span>
        <Switch
          aria-label="Hide and delete secrets"
          checked={settings.hideSecrets}
          onCheckedChange={(checked) => void run({ hideSecrets: checked })}
        />
      </label>
      <div className="settings-row">
        <label className="settings-label" htmlFor="secret-ttl">
          Delete after
        </label>
        <SettingsSelect
          id="secret-ttl"
          disabled={!settings.hideSecrets}
          value={settings.secretTtlMinutes === null ? FOREVER : String(settings.secretTtlMinutes)}
          options={[...secretTtls.map(([m, label]) => [String(m), label] as const), [FOREVER, 'Never'] as const]}
          onChange={(v) => void run({ secretTtlMinutes: toLimit(v) })}
        />
      </div>

      <h3>Links</h3>
      <label className="settings-row">
        <span className="settings-row-text">
          <span className="settings-label">Clean tracking from links</span>
          <span className="settings-hint">
            Removes tracking parameters from copied links. The original stays available to paste.
          </span>
        </span>
        <Switch
          aria-label="Clean tracking from links"
          checked={settings.cleanLinks}
          onCheckedChange={(checked) => void run({ cleanLinks: checked })}
        />
      </label>
      <label className="settings-row">
        <span className="settings-row-text">
          <span className="settings-label">Also clean the clipboard right away</span>
          <span className="settings-hint">Replaces the link on the clipboard as soon as it is copied.</span>
        </span>
        <Switch
          aria-label="Also clean the clipboard right away"
          disabled={!settings.cleanLinks}
          checked={settings.cleanClipboardLinks}
          onCheckedChange={(checked) => void run({ cleanClipboardLinks: checked })}
        />
      </label>

      <h3>History</h3>
      <div className="settings-row">
        <label className="settings-label" htmlFor="max-items">
          Keep at most
        </label>
        <SettingsSelect
          id="max-items"
          value={settings.maxItems === null ? FOREVER : String(settings.maxItems)}
          options={[...itemLimits.map((n) => [String(n), `${n.toLocaleString()} items`] as const), [FOREVER, 'No limit'] as const]}
          onChange={(v) => void run({ maxItems: toLimit(v) })}
        />
      </div>
      <div className="settings-row">
        <label className="settings-label" htmlFor="max-age">
          Keep items for
        </label>
        <SettingsSelect
          id="max-age"
          value={settings.maxAgeDays === null ? FOREVER : String(settings.maxAgeDays)}
          options={[...ageLimits.map(([d, label]) => [String(d), label] as const), [FOREVER, 'Forever'] as const]}
          onChange={(v) => void run({ maxAgeDays: toLimit(v) })}
        />
      </div>
      <p className="settings-hint">Items on boards are always kept.</p>

      <div className="settings-row">
        <span className="settings-row-text">
          <span className="settings-label">Clear history</span>
          <span className="settings-hint">{cleared ?? 'Removes every item that is not on a board.'}</span>
        </span>
        <Button type="button" variant="destructive" onClick={() => setConfirming(true)}>
          Clear history…
        </Button>
      </div>
      <Confirm
        open={confirming}
        title="Clear history?"
        message="Every item that is not on a board will be removed. This can't be undone."
        confirmLabel="Clear history"
        onConfirm={() => void clear()}
        onCancel={() => setConfirming(false)}
      />
    </section>
  );
}
