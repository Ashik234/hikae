// Demo-only stand-in for the Tauri backend. Installed before the real app (src/main.tsx) boots,
// so the popup runs unchanged in a plain browser. Never shipped: only scripts/demo/*.html load it.
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks';
import { emit } from '@tauri-apps/api/event';
import { BOARDS, buildDataset } from './data.mjs';
import pkg from '../../package.json';

type Detail = ReturnType<typeof buildDataset>[number];

declare global {
  interface Window {
    /** Set by record.mjs (Page.addScriptToEvaluateOnNewDocument): measured screenshots + OCR. */
    __DEMO_ASSETS__?: Record<string, unknown>;
    /** Driver hooks. */
    __demo?: {
      emit: typeof emit;
      calls: string[];
      errors: string[];
    };
  }
}

const params = new URLSearchParams(location.search);
const label = params.get('window') ?? 'popup';

let items: Detail[] = buildDataset(window.__DEMO_ASSETS__ ?? {});
let collect = { on: false, itemId: null as number | null, pieces: 0 };
let queue = { active: false, next: 0, total: 0 };

const settings = {
  hotkey: 'Super+Alt+V',
  grabHotkey: 'Super+Shift+X',
  autostart: true,
  theme: 'dark',
  fetchLinkMeta: true,
  ignoreApps: ['keepass.exe', 'keepassxc.exe', '1password.exe', 'bitwarden.exe'],
  maxItems: 1000,
  maxAgeDays: 30,
  welcomeDone: true,
  lastUpdateCheck: null,
  lastVacuum: null,
  popupPlacement: 'cursor',
  popupPos: null,
  autoInstallUpdates: true,
  autoCheckUpdates: true,
  hideSecrets: true,
  secretTtlMinutes: 10,
  cleanLinks: true,
  cleanClipboardLinks: false,
  secretsMarked: true,
  quickPaste: false,
  quickPasteBoard: null,
  quickPasteKeys: 'ctrlAlt',
  viewerPanelWidth: null,
  // The tour and What's new card would cover the popup in every shot.
  tourSeen: true,
  whatsNewSeen: pkg.version,
};

const uiInfo = {
  accent: '#4cc2ff',
  backdrop: 'solid',
  hotkey: 'Win+Alt+V',
  hotkeyFellBack: false,
  grabHotkey: 'Win+Shift+X',
  ocrAvailable: true,
  storeRecovered: false,
  canSave: true,
  updateVersion: null,
  quickPasteTaken: [],
};

const boards = () =>
  BOARDS.map((b) => ({ ...b, itemCount: items.filter((i) => i.summary.boardIds.includes(b.id)).length }));

const KIND_FILTER: Record<string, (kind: string) => boolean> = {
  all: () => true,
  links: (k) => k === 'link',
  images: (k) => k === 'image',
  code: (k) => k === 'code' || k === 'json',
  colors: (k) => k === 'color',
};

/** Same shape as the backend: every term must match; `#name` narrows to a board; secrets are left out. */
function search(query: string, filter: string, boardId: number | null) {
  const terms = query.toLowerCase().split(/\s+/).filter(Boolean);
  const boardTerms = terms.filter((t) => t.startsWith('#') && t.length > 1).map((t) => t.slice(1));
  const words = terms.filter((t) => !t.startsWith('#'));
  return items
    .filter(({ summary: s }) => (KIND_FILTER[filter] ?? KIND_FILTER.all)(s.kind))
    .filter(({ summary: s }) => boardId === null || s.boardIds.includes(boardId))
    .filter(({ summary: s }) =>
      boardTerms.every((t) =>
        s.boardIds.some((id) => BOARDS.find((b) => b.id === id)?.name.toLowerCase().includes(t)),
      ),
    )
    .filter((d) => {
      if (words.length === 0) return true;
      if (d.summary.secret) return false;
      const hay = [d.summary.preview, d.summary.title, d.summary.domain, d.ocrText]
        .filter(Boolean)
        .join('\n')
        .toLowerCase();
      return words.every((t) => hay.includes(t));
    })
    .map((d) => d.summary)
    .sort((a, b) => b.lastCopiedAt - a.lastCopiedAt);
}

function frequent() {
  return [...items]
    .filter((d) => d.summary.useCount >= 4)
    .sort((a, b) => b.summary.useCount - a.summary.useCount)
    .slice(0, 8)
    .map((d) => d.summary);
}

const calls: string[] = [];
const errors: string[] = [];

/** The stage page (stage.html) owns the "window": it grows it for the viewer, hides it, etc. */
type StageWindow = Window & { stage?: { viewerMode(on: boolean): void } };
const stage = () => (window.parent !== window ? (window.parent as StageWindow).stage : undefined);

mockWindows(label);
mockIPC(
  (cmd, args) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push(cmd);
    switch (cmd) {
      case 'search_items':
        return search(String(a.query ?? ''), String(a.filter ?? 'all'), (a.boardId as number | null) ?? null);
      case 'frequent_items':
        return frequent();
      case 'item_detail': {
        const d = items.find((i) => i.summary.id === a.id);
        return d ? { ...d } : null;
      }
      case 'list_boards':
        return boards();
      case 'get_settings':
        return { ...settings };
      case 'update_settings':
        Object.assign(settings, a.settings);
        return { ...settings };
      case 'ui_info':
        return { ...uiInfo };
      case 'collect_status':
        return { ...collect };
      case 'set_collect':
        collect = { on: !!a.on, itemId: null, pieces: 0 };
        return { ...collect };
      case 'queue_status':
        return { ...queue };
      case 'start_paste_queue': {
        const ids = a.ids as number[];
        queue = { active: true, next: 2, total: ids.length };
        void emit('queue-changed', { ...queue });
        return 'pasted';
      }
      case 'stop_paste_queue':
        queue = { active: false, next: 0, total: 0 };
        void emit('queue-changed', { ...queue });
        return null;
      case 'paste_item':
      case 'paste_all':
      case 'paste_item_as':
      case 'paste_original_link':
        return 'pasted';
      case 'viewer_mode':
        stage()?.viewerMode(!!a.on);
        return null;
      case 'add_to_board': {
        const d = items.find((i) => i.summary.id === a.itemId);
        if (d && !d.summary.boardIds.includes(a.boardId as number)) d.summary.boardIds.push(a.boardId as number);
        return null;
      }
      case 'remove_from_board': {
        const d = items.find((i) => i.summary.id === a.itemId);
        if (d) d.summary.boardIds = d.summary.boardIds.filter((b) => b !== a.boardId);
        return null;
      }
      case 'delete_item':
        items = items.filter((i) => i.summary.id !== a.id);
        return null;
      case 'pause_status':
        return { paused: false, until: null };
      case 'last_update_result':
        return { kind: 'upToDate' };
      case 'check_update':
        return null;
      case 'save_image_to_downloads':
        return 'hikae-invoice.png';
      case 'plugin:app|version':
        return pkg.version;
      case 'plugin:autostart|is_enabled':
        return true;
      // Window and clipboard side effects have nothing to do in a browser.
      case 'hide_popup':
      case 'popup_drag_begin':
      case 'open_settings':
      case 'copy_text':
      case 'copy_ocr_text':
      case 'copy_image_as_file':
      case 'set_pause':
        return null;
      default:
        errors.push(`unmocked command: ${cmd}`);
        console.warn('[demo] unmocked command', cmd, args);
        return null;
    }
  },
  { shouldMockEvents: true },
);

window.__demo = { emit, calls, errors };
