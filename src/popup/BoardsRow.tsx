import { orderedBoards } from '../lib/boards';
import { usePopupStore } from '../store';

/** Re-exported for the keyboard code: Pinned first, then by stored position. */
export { orderedBoards };

/** Selecting the active board again clears the filter. */
export const toggleBoard = (id: number) => {
  const s = usePopupStore.getState();
  s.setBoard(s.boardId === id ? null : id);
};

export default function BoardsRow() {
  const boards = usePopupStore((s) => s.boards);
  const boardId = usePopupStore((s) => s.boardId);
  const zone = usePopupStore((s) => s.zone);
  const focus = usePopupStore((s) => s.boardsIndex);
  if (boards.length === 0) return null;
  const ordered = orderedBoards(boards);
  return (
    <section className="strip" data-tour="boards" aria-label="Boards">
      <span className="strip-label">Boards</span>
      <div className="strip-items">
        {ordered.map((b, i) => (
          <button
            type="button"
            key={b.id}
            className="strip-chip"
            data-tour={b.isSnippets ? 'snippets' : undefined}
            aria-pressed={b.id === boardId}
            data-focused={zone === 'boards' && i === Math.min(focus, ordered.length - 1)}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => toggleBoard(b.id)}
          >
            <span className="strip-chip-text">{b.name}</span>
            <span className="strip-count">{b.itemCount}</span>
          </button>
        ))}
      </div>
    </section>
  );
}
