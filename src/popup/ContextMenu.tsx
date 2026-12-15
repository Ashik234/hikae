import { Fragment, useEffect, useRef, useState } from 'react';
import { itemDetail, showInExplorer, type PasteTransform } from '../api';
import { isSnippetItem, pinnedBoard } from '../lib/boards';
import { usePopupStore } from '../store';
import type { ItemDetail, ItemKind } from '../types';
import { appName, copyImageFile, filterByApp, saveImage } from './menuActions';
import { findItem, pasteAsGuarded, pasteGuarded, pasteOriginalGuarded, pinToBoard, removeItem } from './useKeyboard';
import { errorKind } from './viewer/copy';
import '../styles/overlays.css';

const MENU_W = 188;
const SUB_W = 168;
const MENU_ROW_H = 28;
const MENU_PAD = 10; // 4 px padding and the 1 px border, both sides
const SEPARATOR_H = 9; // 1 px rule with 4 px margins
const POPUP_W = 640;
const POPUP_H = 480;
const EDGE = 4;
const PASTE_AS_LABEL = 'Paste as ▸';

interface Entry {
  label: string;
  disabled?: boolean;
  run(): void;
}

const TEXT_PASTE_AS: { label: string; transform: PasteTransform }[] = [
  { label: 'UPPERCASE', transform: 'upper' },
  { label: 'lowercase', transform: 'lower' },
  { label: 'Title Case', transform: 'title' },
  { label: 'Trimmed', transform: 'trimmed' },
  { label: 'One line', transform: 'oneLine' },
];

const PASTE_AS_BY_KIND: Partial<Record<ItemKind, { label: string; transform: PasteTransform }[]>> = {
  color: [
    { label: 'HEX', transform: 'colorHex' },
    { label: 'RGB', transform: 'colorRgb' },
    { label: 'HSL', transform: 'colorHsl' },
  ],
  json: [
    { label: 'Formatted JSON', transform: 'jsonPretty' },
    { label: 'Minified JSON', transform: 'jsonMinify' },
    ...TEXT_PASTE_AS,
  ],
};

/** A file item's "Paste as": Paths is the plain paste (one path per line). */
const FILE_PASTE_AS: { label: string; transform: PasteTransform | null }[] = [
  { label: 'Paths', transform: null },
  { label: 'Names', transform: 'fileNames' },
  { label: 'Paths in quotes', transform: 'filePathsQuoted' },
];

const closeMenu = () => usePopupStore.setState({ menu: null, menuSubOpen: false });

/** Right-click menu for a row or a shelf chip. */
export default function ContextMenu() {
  const menu = usePopupStore((s) => s.menu);
  return menu ? <Menu menu={menu} /> : null;
}

function Menu({ menu }: { menu: { id: number; x: number; y: number } }) {
  const boards = usePopupStore((s) => s.boards);
  const items = usePopupStore((s) => s.items);
  const item = findItem(menu.id);
  const pinned = pinnedBoard(boards);
  const isPinned = !!pinned && !!item?.boardIds.includes(pinned.id);
  const rowIndex = items.findIndex((i) => i.id === menu.id);
  const [active, setActive] = useState(0);
  const subOpen = usePopupStore((s) => s.menuSubOpen);
  const setSubOpen = (open: boolean) => usePopupStore.setState({ menuSubOpen: open });
  const [subActive, setSubActive] = useState(0);

  const kind = item?.kind;
  const isFile = kind === 'file';
  // "Show in Explorer" needs an existing path, so a file item's detail is read once.
  const [detail, setDetail] = useState<ItemDetail | null>(null);
  useEffect(() => {
    if (!isFile) return;
    let stale = false;
    itemDetail(menu.id)
      .then((d) => !stale && setDetail(d))
      .catch((err) => console.warn('item detail failed', errorKind(err)));
    return () => {
      stale = true;
    };
  }, [isFile, menu.id]);
  const anyExists = !!detail?.files?.some((f) => f.exists);
  const snippet = !!item && isSnippetItem(item, boards);
  const isImage = kind === 'image';
  const canPasteAs = !!kind && !isImage;
  const subEntries: Entry[] = isFile
    ? FILE_PASTE_AS.map((p) => ({
        label: p.label,
        run: () => void (p.transform ? pasteAsGuarded(menu.id, p.transform) : pasteGuarded(menu.id, true)),
      }))
    : canPasteAs
    ? [
        { label: 'Plain text', run: () => void pasteGuarded(menu.id, true) },
        ...(PASTE_AS_BY_KIND[kind] ?? TEXT_PASTE_AS).map((p) => ({ label: p.label, run: () => void pasteAsGuarded(menu.id, p.transform) })),
        ...(kind === 'link'
          ? [{ label: 'Markdown link', run: () => void pasteAsGuarded(menu.id, 'markdownLink') }]
          : []),
        ...(snippet ? [{ label: 'Without placeholders', run: () => void pasteAsGuarded(menu.id, 'noPlaceholders') }] : []),
      ]
    : [];

  const entries: Entry[] = [
    { label: 'Paste', run: () => void pasteGuarded(menu.id, false) },
    ...(canPasteAs ? [{ label: PASTE_AS_LABEL, run: () => {} }] : []),
    ...(kind === 'link' && item?.original
      ? [{ label: 'Paste original link', run: () => void pasteOriginalGuarded(menu.id) }]
      : []),
    {
      label: 'Preview',
      disabled: rowIndex < 0, // the preview follows the list selection
      run: () => usePopupStore.setState({ selected: rowIndex, previewOpen: true }),
    },
    ...(isFile
      ? [
          {
            label: 'Show in Explorer',
            disabled: !anyExists,
            run: () =>
              void showInExplorer(menu.id).catch((err) => {
                console.warn('show in explorer failed', errorKind(err));
                usePopupStore.getState().showNote('Files not found');
              }),
          },
        ]
      : []),
    ...(item?.sourceApp
      ? [{ label: `Show only from ${appName(item.sourceApp)}`, run: () => filterByApp(item.sourceApp!) }]
      : []),
    ...(isImage
      ? [
          { label: 'Save to Downloads', run: () => void saveImage(menu.id) },
          { label: 'Copy as file', run: () => void copyImageFile(menu.id) },
        ]
      : []),
    { label: 'Add to board…', run: () => usePopupStore.setState({ pickerOpen: true, pickerItemId: menu.id }) },
    { label: isPinned ? 'Unpin' : 'Pin', disabled: !pinned, run: () => void pinToBoard(menu.id, true) },
    { label: 'Delete', run: () => void removeItem(menu.id) },
  ];
  const subIndex = entries.findIndex((e) => e.label === PASTE_AS_LABEL);

  const activate = (entry: Entry | undefined) => {
    if (!entry || entry.disabled) return;
    closeMenu();
    entry.run();
  };

  const openSub = () => {
    setSubActive(0);
    setSubOpen(true);
  };

  // Whatever closes the menu, the next one starts with its submenu shut.
  useEffect(() => () => usePopupStore.setState({ menuSubOpen: false }), []);

  const latest = useRef({ entries, active, subOpen, subEntries, subActive });
  latest.current = { entries, active, subOpen, subEntries, subActive };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.isComposing || e.keyCode === 229) return;
      const { entries: list, active: i, subOpen: open, subEntries: subs, subActive: si } = latest.current;
      const hasSub = list[i]?.label === PASTE_AS_LABEL;
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        const step = e.key === 'ArrowDown' ? 1 : -1;
        if (open) setSubActive((si + step + subs.length) % subs.length);
        else setActive((i + step + list.length) % list.length);
      } else if (e.key === 'ArrowRight' && hasSub && !open) {
        e.preventDefault();
        openSub();
      } else if (e.key === 'ArrowLeft' && open) {
        e.preventDefault();
        setSubOpen(false);
      } else if (e.key === 'Enter') {
        e.preventDefault();
        if (open) activate(subs[si]);
        else if (hasSub) openSub();
        else activate(list[i]);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const height = entries.length * MENU_ROW_H + SEPARATOR_H + MENU_PAD;
  const left = Math.max(EDGE, Math.min(menu.x, POPUP_W - MENU_W - EDGE));
  const top = Math.max(EDGE, Math.min(menu.y, POPUP_H - height - EDGE));
  const subHeight = subEntries.length * MENU_ROW_H + MENU_PAD;
  const subLeft = left + MENU_W + SUB_W + EDGE <= POPUP_W ? left + MENU_W - 2 : left - SUB_W + 2;
  const subTop = Math.max(EDGE, Math.min(top + 5 + subIndex * MENU_ROW_H, POPUP_H - subHeight - EDGE));

  return (
    <div className="overlay-scrim" onMouseDown={closeMenu} onContextMenu={(e) => e.preventDefault()}>
      <ul
        className="ctx-menu"
        data-slot="menu"
        role="menu"
        aria-label="Item actions"
        style={{ left, top, width: MENU_W }}
        onMouseDown={(e) => e.stopPropagation()}
      >
        {entries.map((entry, i) => (
          <Fragment key={entry.label}>
            {/* Delete sits apart; the separator is not an entry, so the arrow keys never land on it. */}
            {i === entries.length - 1 && <li role="separator" className="ctx-sep" />}
            <li
              role="menuitem"
              data-slot="menu-item"
              aria-disabled={entry.disabled || undefined}
              aria-haspopup={i === subIndex ? 'menu' : undefined}
              data-active={i === active}
              className="ctx-item"
              onMouseEnter={() => {
                setActive(i);
                if (i === subIndex) openSub();
                else setSubOpen(false);
              }}
              onClick={() => (i === subIndex ? openSub() : activate(entry))}
            >
              {entry.label}
            </li>
          </Fragment>
        ))}
      </ul>
      {subOpen && subEntries.length > 0 && (
        <ul
          className="ctx-menu"
          data-slot="menu"
          role="menu"
          aria-label="Paste as"
          style={{ left: subLeft, top: subTop, width: SUB_W }}
          onMouseDown={(e) => e.stopPropagation()}
        >
          {subEntries.map((entry, i) => (
            <li
              key={entry.label}
              role="menuitem"
              data-slot="menu-item"
              data-active={i === subActive}
              className="ctx-item"
              onMouseEnter={() => setSubActive(i)}
              onClick={() => activate(entry)}
            >
              {entry.label}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
