import { useVirtualizer, type VirtualItem } from '@tanstack/react-virtual';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { usePopupStore } from '../store';
import ItemRow from './ItemRow';

export const LIST_ID = 'history-list';
const FALLBACK_ROW_H = 52;
const LIST_PAD = 4;

/** Row height from the `--row-h` token (jsdom and early renders fall back to 52 px). */
function readRowHeight(): number {
  const raw = getComputedStyle(document.documentElement).getPropertyValue('--row-h');
  return parseFloat(raw) || FALLBACK_ROW_H;
}

/**
 * Number hints 1–9 go to the first nine rows the user can see: rows whose top edge is not
 * scrolled off and that are at least half inside the viewport. Returns index → hint.
 */
export function numberHints(
  rows: VirtualItem[],
  scrollTop: number,
  viewportHeight: number,
): Map<number, number> {
  const hints = new Map<number, number>();
  for (const row of rows) {
    if (hints.size === 9) break;
    const topVisible = row.start >= scrollTop - 1;
    const mostlyIn = row.start + row.size / 2 <= scrollTop + viewportHeight;
    if (topVisible && mostlyIn) hints.set(row.index, hints.size + 1);
  }
  return hints;
}

/** Hint map of the most recent committed render; Ctrl+N reads this, never recomputes. */
let renderedHints = new Map<number, number>();

/** Row index showing hint `n` right now, or undefined. */
export function renderedIndexForHint(n: number): number | undefined {
  for (const [index, hint] of renderedHints) if (hint === n) return index;
  return undefined;
}

export default function ItemList() {
  const items = usePopupStore((s) => s.items);
  const selected = usePopupStore((s) => s.selected);
  const multi = usePopupStore((s) => s.multi);
  const query = usePopupStore((s) => s.query);
  const pending = usePopupStore((s) => s.pending);
  const scrollRef = useRef<HTMLDivElement>(null);
  const [rowH] = useState(readRowHeight);

  const getItemKey = useCallback((i: number) => items[i].id, [items]);

  const virtualizer = useVirtualizer({
    count: items.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => rowH,
    getItemKey,
    paddingStart: LIST_PAD,
    paddingEnd: LIST_PAD,
    scrollPaddingStart: LIST_PAD,
    scrollPaddingEnd: LIST_PAD,
    overscan: 4,
  });

  useEffect(() => {
    if (items.length > 0) virtualizer.scrollToIndex(selected, { align: 'auto' });
  }, [selected, items, virtualizer]);

  const rows = virtualizer.getVirtualItems();
  const hints =
    items.length === 0
      ? new Map<number, number>()
      : numberHints(rows, virtualizer.scrollOffset ?? 0, virtualizer.scrollRect?.height ?? 0);

  // Publish after commit so Ctrl+N matches what is on screen.
  useEffect(() => {
    renderedHints = hints;
  });
  useEffect(() => () => void (renderedHints = new Map()), []);

  const orders = useMemo(() => new Map(multi.map((id, i) => [id, i + 1])), [multi]);

  const onSelect = useCallback((index: number) => usePopupStore.setState({ selected: index }), []);

  if (items.length === 0) {
    return (
      <div className="list-empty" id={LIST_ID} role="listbox" aria-label="Clipboard history">
        {/* While results load the area stays blank, so a summon never flashes the empty message. */}
        {pending ? null : query ? (
          <p>No matches for “{query}”</p>
        ) : (
          <p>Nothing here yet. Copy text, a link or an image and it shows up here.</p>
        )}
      </div>
    );
  }

  return (
    <div className="list" ref={scrollRef}>
      <div
        id={LIST_ID}
        role="listbox"
        aria-label="Clipboard history"
        className="list-inner"
        style={{ height: virtualizer.getTotalSize() }}
      >
        {rows.map((row) => (
          <ItemRow
            key={row.key}
            item={items[row.index]}
            index={row.index}
            hint={hints.get(row.index) ?? null}
            selected={row.index === selected}
            order={orders.get(items[row.index].id) ?? null}
            top={row.start}
            onSelect={onSelect}
          />
        ))}
      </div>
    </div>
  );
}
