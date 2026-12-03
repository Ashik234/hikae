import { create } from 'zustand';
import { frequentItems, listBoards, searchItems } from './api';
import type { Board, Filter, ItemSummary } from './types';

export type Zone = 'list' | 'shelf' | 'boards';

export interface PopupState {
  query: string;
  filter: Filter;
  boardId: number | null;
  items: ItemSummary[];
  frequent: ItemSummary[];
  boards: Board[];
  selected: number;
  zone: Zone;
  previewOpen: boolean;
  pickerOpen: boolean;
  /** Item the board picker acts on (set when the picker opens). */
  pickerItemId: number | null;
  /** Focused chip in the Frequent shelf / Boards row (when that zone is active). */
  shelfIndex: number;
  boardsIndex: number;
  menu: { id: number; x: number; y: number } | null;
  /** True from a query/filter/summon change until the matching refresh has landed. */
  pending: boolean;
  setQuery(q: string): void;
  setFilter(f: Filter): void;
  setBoard(id: number | null): void;
  /** Re-runs search + frequent + boards; keeps selection clamped. */
  refresh(): Promise<void>;
  move(delta: number): void;
  /** Flushes the debounce timer and awaits the latest refresh, so `items` is fresh. */
  settle(): Promise<void>;
  /** On popup-shown: clears items/query/filter/board, selected=0, zone='list', closes overlays; pending until refreshed. */
  reset(): void;
}

const QUERY_DEBOUNCE_MS = 30;
let requestCounter = 0;
let queryTimer: ReturnType<typeof setTimeout> | undefined;
let latestRefresh: Promise<void> | undefined;

const initial = {
  query: '',
  filter: 'all' as Filter,
  boardId: null as number | null,
  selected: 0,
  zone: 'list' as Zone,
  previewOpen: false,
  pickerOpen: false,
  pickerItemId: null as number | null,
  shelfIndex: 0,
  boardsIndex: 0,
  menu: null as PopupState['menu'],
};

export const usePopupStore = create<PopupState>((set, get) => ({
  ...initial,
  items: [],
  frequent: [],
  boards: [],
  pending: false,

  setQuery(q) {
    set({ query: q, selected: 0, pending: true });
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
        set((s) => ({
          items,
          frequent,
          boards,
          pending: false,
          selected: Math.max(0, Math.min(s.selected, items.length - 1)),
        }));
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

  reset() {
    clearTimeout(queryTimer);
    queryTimer = undefined;
    latestRefresh = undefined;
    set({ ...initial, items: [], pending: true });
  },
}));
