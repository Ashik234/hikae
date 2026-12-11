import { create } from 'zustand';
import { frequentItems, listBoards, searchItems, viewerMode } from './api';
import type { TextModel, WordRange } from './popup/viewer/textModel';
import { rangeText } from './popup/viewer/textModel';
import type { Board, CollectStatus, Filter, ItemKind, ItemSummary, OcrWordBox, QueueStatus } from './types';

export type Zone = 'list' | 'shelf' | 'boards';

export type FlipDelta = 1 | -1 | 'first' | 'last';

/**
 * The image to show after a flip: the previous/next image in list order (skipping other kinds),
 * or the first/last image. null when there is none in that direction.
 */
export function nextImageId(items: ItemSummary[], currentId: number, delta: FlipDelta): number | null {
  const images = items.filter((i) => i.kind === 'image');
  if (delta === 'first') return images[0]?.id ?? null;
  if (delta === 'last') return images[images.length - 1]?.id ?? null;
  const at = images.findIndex((i) => i.id === currentId);
  if (at < 0) return null;
  return images[at + delta]?.id ?? null;
}

export type ZoomKind = 'in' | 'out' | 'fit' | 'actual';

export interface PopupState {
  query: string;
  filter: Filter;
  boardId: number | null;
  items: ItemSummary[];
  frequent: ItemSummary[];
  boards: Board[];
  selected: number;
  /**
   * The selection was moved with ↑/↓ since the query was last edited. While a query is typed,
   * Space then opens the viewer (or toggles the preview) instead of typing a space.
   */
  navigated: boolean;
  zone: Zone;
  previewOpen: boolean;
  /** The large image viewer replaces the list while open. */
  viewerOpen: boolean;
  viewerItemId: number | null;
  /** The viewer's OCR text panel (T). */
  viewerPanelOpen: boolean;
  /** The viewed image's text model (set by the text panel). */
  viewerText: { itemId: number; model: TextModel; words: OcrWordBox[] } | null;
  /** The selected word range (word indexes), shared by the overlay and the panel. */
  viewerSelection: { itemId: number; anchor: number; focus: number } | null;
  /** The line the pointer is over, in the overlay or the panel. */
  viewerHoverLine: number | null;
  /** Latest zoom key for the viewer's ZoomLayer; `seq` makes repeats distinct. */
  zoomCmd: { kind: ZoomKind; seq: number } | null;
  pickerOpen: boolean;
  /** Item the board picker acts on (set when the picker opens). */
  pickerItemId: number | null;
  /** Focused chip in the Frequent shelf / Boards row (when that zone is active). */
  shelfIndex: number;
  boardsIndex: number;
  menu: { id: number; x: number; y: number } | null;
  /** The context menu's "Paste as" submenu is open (Esc closes it before the menu). */
  menuSubOpen: boolean;
  /** A short popup note ("Saved …"); `seq` restarts its timer when the same text repeats. */
  note: { text: string; seq: number } | null;
  showNote(text: string): void;
  /** A note to show at the next popup open (kept through `reset`, which turns it into `note`). */
  pendingNote: string | null;
  noteOnNextShow(text: string): void;
  clearNote(): void;
  /** The secret the user pressed "Show" on; cleared when the selection moves or the popup hides. */
  revealedId: number | null;
  /** The link whose original (untrimmed) URL the preview shows; same lifetime as `revealedId`. */
  originalShownId: number | null;
  /** The preview shows the item's text as a QR code (Ctrl+Q); cleared when the preview closes or the selection moves. */
  qrShown: boolean;
  toggleQr(): void;
  /** Bumped on summon and once a minute while visible, so secret expiry text re-renders. */
  clock: number;
  tick(): void;
  /** True from a query/filter/summon change until the matching refresh has landed. */
  pending: boolean;
  /** Collect mode; off at every startup (not a setting), loaded on popup show and by `collect-changed`. */
  collect: CollectStatus;
  setCollect(status: CollectStatus): void;
  /** Paste one by one; off at every startup, loaded on popup show and by `queue-changed`. */
  queue: QueueStatus;
  setQueue(status: QueueStatus): void;
  /** Ids picked for the paste queue / "Paste all", in pick order (max MULTI_MAX). Survives search and filter changes. */
  multi: number[];
  /** Kind of each picked item, so a picked image still blocks "Paste all" after it leaves the list. */
  multiKinds: Record<number, ItemKind>;
  /** Adds or removes an item; a pick beyond MULTI_MAX is refused. */
  toggleMulti(id: number): void;
  clearMulti(): void;
  /** Removes a deleted item from the selection. */
  dropMulti(id: number): void;
  setQuery(q: string): void;
  setFilter(f: Filter): void;
  setBoard(id: number | null): void;
  /** Re-runs search + frequent + boards; keeps selection clamped. */
  refresh(): Promise<void>;
  move(delta: number): void;
  /** Flushes the debounce timer and awaits the latest refresh, so `items` is fresh. */
  settle(): Promise<void>;
  /** On popup-shown: clears items/query/filter/board, selected=0, zone='list', closes overlays and the viewer; pending until refreshed. */
  reset(): void;
  /** Shows image `id` in the viewer and selects it; grows the window on first open. */
  openViewer(id: number): void;
  /** Back to the list with the viewed image selected; restores the window size. */
  closeViewer(): void;
  flipViewer(delta: FlipDelta): void;
  toggleViewerPanel(): void;
  zoomViewer(kind: ZoomKind): void;
  setViewerText(itemId: number, model: TextModel, words: OcrWordBox[]): void;
  /** Selects `range` on the viewed image, or clears the selection with null. */
  selectWords(range: WordRange | null): void;
  selectAllWords(): void;
  hoverLine(line: number | null): void;
  /** The selected text, or null when nothing is selected on the viewed image. */
  selectedText(): string | null;
}

/** The most items a paste queue or "Paste all" takes. */
export const MULTI_MAX = 50;
const QUERY_DEBOUNCE_MS = 30;
let requestCounter = 0;
let queryTimer: ReturnType<typeof setTimeout> | undefined;
let latestRefresh: Promise<void> | undefined;

const initial = {
  query: '',
  filter: 'all' as Filter,
  boardId: null as number | null,
  selected: 0,
  navigated: false,
  zone: 'list' as Zone,
  previewOpen: false,
  viewerOpen: false,
  viewerItemId: null as number | null,
  viewerPanelOpen: false,
  viewerText: null as PopupState['viewerText'],
  viewerSelection: null as PopupState['viewerSelection'],
  viewerHoverLine: null as number | null,
  zoomCmd: null as PopupState['zoomCmd'],
  pickerOpen: false,
  pickerItemId: null as number | null,
  shelfIndex: 0,
  boardsIndex: 0,
  menu: null as PopupState['menu'],
  menuSubOpen: false,
  note: null as PopupState['note'],
  revealedId: null as number | null,
  originalShownId: null as number | null,
  qrShown: false,
  multi: [] as number[],
  multiKinds: {} as Record<number, ItemKind>,
};

export const usePopupStore = create<PopupState>((set, get) => ({
  ...initial,
  items: [],
  frequent: [],
  boards: [],
  pending: false,
  collect: { on: false, itemId: null, pieces: 0 },
  setCollect(status) {
    set({ collect: status });
  },
  queue: { active: false, next: 0, total: 0 },
  setQueue(status) {
    set({ queue: status });
  },
  toggleMulti(id) {
    set((s) => {
      if (s.multi.includes(id)) {
        const { [id]: _gone, ...kinds } = s.multiKinds;
        return { multi: s.multi.filter((m) => m !== id), multiKinds: kinds };
      }
      if (s.multi.length >= MULTI_MAX) return {};
      const item = s.items.find((i) => i.id === id) ?? s.frequent.find((i) => i.id === id);
      return { multi: [...s.multi, id], multiKinds: { ...s.multiKinds, [id]: item?.kind ?? 'text' } };
    });
  },
  dropMulti(id) {
    set((s) => {
      if (!s.multi.includes(id)) return {};
      const { [id]: _gone, ...kinds } = s.multiKinds;
      return { multi: s.multi.filter((m) => m !== id), multiKinds: kinds };
    });
  },
  clearMulti() {
    set({ multi: [], multiKinds: {} });
  },

  setQuery(q) {
    set((s) => ({ query: q, selected: 0, pending: true, navigated: s.navigated && q === s.query }));
    clearTimeout(queryTimer);
    queryTimer = setTimeout(() => {
      queryTimer = undefined;
      void get().refresh();
    }, QUERY_DEBOUNCE_MS);
  },
  setFilter(f) {
    set({ filter: f, selected: 0 });
    void get().refresh();
  },
  setBoard(id) {
    set({ boardId: id, selected: 0 });
    void get().refresh();
  },

  refresh() {
    const req = ++requestCounter;
    set({ pending: true });
    const { query, filter, boardId } = get();
    const run = (async () => {
      try {
        const [items, frequent, boards] = await Promise.all([
          searchItems(query, filter, boardId),
          frequentItems(),
          listBoards(),
        ]);
        if (req !== requestCounter) return; // stale response
        set((s) => {
          // An open viewer keeps its image by id (spec answer 4), so the selection follows it.
          const viewed = s.viewerOpen ? items.findIndex((i) => i.id === s.viewerItemId) : -1;
          return {
            items,
            frequent,
            boards,
            pending: false,
            selected: viewed >= 0 ? viewed : Math.max(0, Math.min(s.selected, items.length - 1)),
          };
        });
        const { viewerOpen, viewerItemId } = get();
        if (viewerOpen && !items.some((i) => i.id === viewerItemId)) get().closeViewer();
      } catch (err) {
        if (req === requestCounter) set({ pending: false });
        throw err;
      }
    })();
    latestRefresh = run;
    return run;
  },

  async settle() {
    if (queryTimer !== undefined) {
      clearTimeout(queryTimer);
      queryTimer = undefined;
      void get().refresh().catch(() => {});
    } else if (get().pending && !latestRefresh) {
      void get().refresh().catch(() => {});
    }
    // A newer refresh may start while we wait; loop until the latest one is the one we awaited.
    for (let seen: Promise<void> | undefined; latestRefresh && latestRefresh !== seen; ) {
      seen = latestRefresh;
      try {
        await seen;
      } catch {
        // a failed refresh leaves the previous items; the caller proceeds with them
      }
    }
  },

  move(delta) {
    set((s) => ({
      selected: Math.max(0, Math.min(s.selected + delta, s.items.length - 1)),
    }));
  },

  showNote(text) {
    set((s) => ({ note: { text, seq: (s.note?.seq ?? 0) + 1 } }));
  },

  pendingNote: null as string | null,
  noteOnNextShow(text) {
    set({ pendingNote: text });
  },

  clearNote() {
    set({ note: null });
  },

  clock: Date.now(),
  tick() {
    set({ clock: Date.now() });
  },

  reset() {
    clearTimeout(queryTimer);
    queryTimer = undefined;
    latestRefresh = undefined;
    set((s) => ({
      ...initial,
      items: [],
      pending: true,
      clock: Date.now(),
      // A note queued while the popup was hidden shows now, once.
      note: s.pendingNote === null ? null : { text: s.pendingNote, seq: (s.note?.seq ?? 0) + 1 },
      pendingNote: null,
    }));
  },

  openViewer(id) {
    const { items, viewerOpen } = get();
    const at = items.findIndex((i) => i.id === id);
    if (at < 0 || items[at].kind !== 'image') return;
    set((s) => ({
      viewerOpen: true,
      viewerItemId: id,
      selected: at,
      previewOpen: false,
      ...(s.viewerItemId !== id ? { viewerSelection: null, viewerHoverLine: null } : {}),
    }));
    if (!viewerOpen) {
      // On failure the viewer stays in the normal-size popup (spec answer 2).
      viewerMode(true).catch((err) => console.warn('viewer resize failed; showing it in the popup', err));
    }
  },

  closeViewer() {
    const { items, viewerOpen, viewerItemId } = get();
    if (!viewerOpen) return;
    const at = items.findIndex((i) => i.id === viewerItemId);
    set((s) => ({
      viewerOpen: false,
      viewerItemId: null,
      viewerPanelOpen: false,
      viewerText: null,
      viewerSelection: null,
      viewerHoverLine: null,
      selected: at >= 0 ? at : Math.max(0, Math.min(s.selected, items.length - 1)),
    }));
    viewerMode(false).catch((err) => console.warn('viewer restore failed', err));
  },

  toggleQr() {
    set((s) => ({ qrShown: !s.qrShown }));
  },

  toggleViewerPanel() {
    set((s) => ({
      viewerPanelOpen: !s.viewerPanelOpen,
      ...(s.viewerPanelOpen ? { viewerSelection: null, viewerHoverLine: null } : {}),
    }));
  },

  zoomViewer(kind) {
    set((s) => ({ zoomCmd: { kind, seq: (s.zoomCmd?.seq ?? 0) + 1 } }));
  },

  setViewerText(itemId, model, words) {
    set({ viewerText: { itemId, model, words } });
  },

  selectWords(range) {
    const { viewerItemId, viewerSelection: cur } = get();
    const next = range && viewerItemId !== null ? { itemId: viewerItemId, ...range } : null;
    // An unchanged range (a drag over the same word) must not wake every subscriber.
    if (next && cur && cur.itemId === next.itemId && cur.anchor === next.anchor && cur.focus === next.focus) return;
    set({ viewerSelection: next });
  },

  selectAllWords() {
    const { viewerText, viewerItemId } = get();
    if (!viewerText || viewerText.itemId !== viewerItemId) return;
    const { order } = viewerText.model;
    if (order.length === 0) return;
    get().selectWords({ anchor: order[0], focus: order[order.length - 1] });
  },

  hoverLine(line) {
    set({ viewerHoverLine: line });
  },

  selectedText() {
    const { viewerSelection: sel, viewerText: t, viewerItemId } = get();
    if (!sel || !t || sel.itemId !== viewerItemId || t.itemId !== viewerItemId) return null;
    return rangeText(t.model, t.words, sel);
  },

  flipViewer(delta) {
    const { items, viewerOpen, viewerItemId } = get();
    if (!viewerOpen || viewerItemId === null) return;
    const next = nextImageId(items, viewerItemId, delta);
    // At the first or last image nothing changes, so the selection stays.
    if (next !== null && next !== viewerItemId) {
      set({ viewerSelection: null, viewerHoverLine: null });
      get().openViewer(next);
    }
  },
}));
