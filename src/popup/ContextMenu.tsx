import { useEffect, useRef, useState } from 'react';
import { usePopupStore } from '../store';
import { findItem, pasteGuarded, pinToBoard, removeItem } from './useKeyboard';
import '../styles/overlays.css';

const MENU_W = 188;
const MENU_ROW_H = 28;
const MENU_PAD = 8;
const POPUP_W = 640;
const POPUP_H = 480;
const EDGE = 4;

interface Entry {
  label: string;
  disabled?: boolean;
  run(): void;
}

const closeMenu = () => usePopupStore.setState({ menu: null });

/** Right-click menu for a row or a shelf chip. */
export default function ContextMenu() {
  const menu = usePopupStore((s) => s.menu);
  return menu ? <Menu menu={menu} /> : null;
}

function Menu({ menu }: { menu: { id: number; x: number; y: number } }) {
  const boards = usePopupStore((s) => s.boards);
  const items = usePopupStore((s) => s.items);
  const item = findItem(menu.id);
  const pinned = boards.find((b) => b.isSystem);
  const isPinned = !!pinned && !!item?.boardIds.includes(pinned.id);
  const rowIndex = items.findIndex((i) => i.id === menu.id);
  const [active, setActive] = useState(0);

  const entries: Entry[] = [
    { label: 'Paste', run: () => void pasteGuarded(menu.id, false) },
    { label: 'Paste as plain text', run: () => void pasteGuarded(menu.id, true) },
    {
      label: 'Preview',
      disabled: rowIndex < 0, // the preview follows the list selection
      run: () => usePopupStore.setState({ selected: rowIndex, previewOpen: true }),
    },
    { label: 'Add to board…', run: () => usePopupStore.setState({ pickerOpen: true, pickerItemId: menu.id }) },
    { label: isPinned ? 'Unpin' : 'Pin', disabled: !pinned, run: () => void pinToBoard(menu.id, true) },
    { label: 'Delete', run: () => void removeItem(menu.id) },
  ];

  const activate = (entry: Entry | undefined) => {
    if (!entry || entry.disabled) return;
    closeMenu();
    entry.run();
  };

  const latest = useRef({ entries, active });
  latest.current = { entries, active };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.isComposing || e.keyCode === 229) return;
      const { entries: list, active: i } = latest.current;
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        setActive((i + (e.key === 'ArrowDown' ? 1 : list.length - 1)) % list.length);
      } else if (e.key === 'Enter') {
        e.preventDefault();
        activate(list[i]);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const height = entries.length * MENU_ROW_H + MENU_PAD;
  const left = Math.max(EDGE, Math.min(menu.x, POPUP_W - MENU_W - EDGE));
  const top = Math.max(EDGE, Math.min(menu.y, POPUP_H - height - EDGE));

  return (
    <div className="overlay-scrim" onMouseDown={closeMenu} onContextMenu={(e) => e.preventDefault()}>
      <ul
        className="ctx-menu"
        role="menu"
        aria-label="Item actions"
        style={{ left, top, width: MENU_W }}
        onMouseDown={(e) => e.stopPropagation()}
      >
        {entries.map((entry, i) => (
          <li
            key={entry.label}
            role="menuitem"
            aria-disabled={entry.disabled || undefined}
            data-active={i === active}
            className="ctx-item"
            onMouseEnter={() => setActive(i)}
            onClick={() => activate(entry)}
          >
            {entry.label}
          </li>
        ))}
      </ul>
    </div>
  );
}
