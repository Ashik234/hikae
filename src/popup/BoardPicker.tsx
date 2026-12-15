import { useEffect, useRef, useState } from 'react';
import { addToBoard, createBoard, removeFromBoard } from '../api';
import { usePopupStore } from '../store';
import type { Board } from '../types';
import { orderedBoards } from './BoardsRow';
import { CheckIcon, PlusIcon } from './icons';
import '../styles/overlays.css';

type Option = { kind: 'create'; name: string } | { kind: 'board'; board: Board; member: boolean };

const errorText = (err: unknown) =>
  typeof err === 'string' ? err : err instanceof Error ? err.message : 'Something went wrong';

const close = () => usePopupStore.setState({ pickerOpen: false, pickerItemId: null });

/** Small overlay: pick a board for an item, or type a new name to create one. */
export default function BoardPicker() {
  const open = usePopupStore((s) => s.pickerOpen);
  return open ? <Picker /> : null;
}

function Picker() {
  const boards = usePopupStore((s) => s.boards);
  const itemId = usePopupStore((s) => s.pickerItemId ?? s.items[s.selected]?.id);
  const item = usePopupStore((s) =>
    itemId === undefined ? undefined : (s.items.find((i) => i.id === itemId) ?? s.frequent.find((i) => i.id === itemId)),
  );
  const [text, setText] = useState('');
  const [index, setIndex] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  const name = text.trim();
  const lower = name.toLowerCase();
  const options: Option[] = orderedBoards(boards)
    .filter((b) => b.name.toLowerCase().includes(lower))
    .map((board) => ({ kind: 'board', board, member: item?.boardIds.includes(board.id) ?? false }));
  if (name && !boards.some((b) => b.name.toLowerCase() === lower)) options.unshift({ kind: 'create', name });
  const active = Math.min(index, options.length - 1);

  const toggle = async (board: Board, member: boolean) => {
    if (member) await removeFromBoard(itemId!, board.id);
    else await addToBoard(itemId!, board.id);
  };

  const choose = async (opt: Option | undefined) => {
    if (!opt || itemId === undefined) return;
    try {
      if (opt.kind === 'create') {
        // Never create a duplicate: reuse a board that already has this name.
        const existing = boards.find((b) => b.name.toLowerCase() === opt.name.toLowerCase());
        const board = existing ?? (await createBoard(opt.name));
        await toggle(board, false);
      } else await toggle(opt.board, opt.member);
      await usePopupStore.getState().refresh();
      close();
    } catch (err) {
      setError(errorText(err));
    }
  };

  // Keys are handled on window so they work even if focus drifts off the input.
  const latest = useRef({ options, active, choose });
  latest.current = { options, active, choose };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.isComposing || e.keyCode === 229) return;
      const { options: opts, active: i, choose: pick } = latest.current;
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        if (opts.length) setIndex((i + (e.key === 'ArrowDown' ? 1 : opts.length - 1)) % opts.length);
      } else if (e.key === 'Enter') {
        e.preventDefault();
        void pick(opts[i]);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  useEffect(() => {
    inputRef.current?.focus();
    return () => document.querySelector<HTMLInputElement>('.search-input')?.focus();
  }, []);

  return (
    <div className="overlay-scrim" onMouseDown={close}>
      <div
        className="picker"
        data-slot="picker"
        role="dialog"
        aria-label="Add to board"
        onMouseDown={(e) => e.stopPropagation()}
      >
        <input
          ref={inputRef}
          className="picker-input"
          type="text"
          aria-label="Board name"
          placeholder="Find or create a board"
          spellCheck={false}
          autoComplete="off"
          value={text}
          onChange={(e) => {
            setText(e.target.value);
            setIndex(0);
            setError(null);
          }}
        />
        <ul className="picker-list" role="listbox" aria-label="Boards">
          {options.map((opt, i) => (
            <li
              key={opt.kind === 'create' ? 'create' : opt.board.id}
              role="option"
              aria-selected={i === active}
              className="picker-option"
              data-slot="picker-option"
              onMouseEnter={() => setIndex(i)}
              onClick={() => void choose(opt)}
            >
              {opt.kind === 'create' ? (
                <>
                  <PlusIcon />
                  <span>Create “{opt.name}”</span>
                </>
              ) : (
                <>
                  <span className="picker-check">{opt.member && <CheckIcon />}</span>
                  <span className="picker-name">{opt.board.name}</span>
                  <span className="strip-count">{opt.board.itemCount}</span>
                </>
              )}
            </li>
          ))}
          {options.length === 0 && <li className="picker-empty">No boards</li>}
        </ul>
        {error && (
          <p className="picker-error" role="alert">
            {error}
          </p>
        )}
      </div>
    </div>
  );
}
