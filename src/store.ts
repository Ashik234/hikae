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
  setQuery(q: string): void;
  setFilter(f: Filter): void;
  setBoard(id: number | null): void;
  /** Re-runs search + frequent + boards; keeps selection clamped. */
  refresh(): Promise<void>;
  move(delta: number): void;
  /** On popup-shown: clears query/filter/board, selected=0, zone='list', closes overlays. */
  reset(): void;
}

const QUERY_DEBOUNCE_MS = 30;
let requestCounter = 0;
let queryTimer: ReturnType<typeof setTimeout> | undefined;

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

  setQuery(q) {
    set({ query: q, selected: 0 });
    clearTimeout(queryTimer);
    queryTimer = setTimeout(() => void get().refresh(), QUERY_DEBOUNCE_MS);
  },
  setFilter(f) {
    set({ filter: f, selected: 0 });
    void get().refresh();
  },
  setBoard(id) {
    set({ boardId: id, selected: 0 });
    void get().refresh();
  },

  async refresh() {
    const req = ++requestCounter;
    const { query, filter, boardId } = get();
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
      selected: Math.max(0, Math.min(s.selected, items.length - 1)),
    }));
  },

  move(delta) {
    set((s) => ({
      selected: Math.max(0, Math.min(s.selected + delta, s.items.length - 1)),
    }));
  },

  reset() {
    clearTimeout(queryTimer);
    set({ ...initial });
  },
}));
