import { useCallback, useEffect, useState } from 'react';
import { deleteBoard, listBoards, renameBoard, reorderBoards } from '../api';
import type { Board } from '../types';
import Confirm from '../components/Confirm';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';

export default function Boards() {
  const [boards, setBoards] = useState<Board[]>([]);
  const [renaming, setRenaming] = useState<{ id: number; name: string } | null>(null);
  const [deleting, setDeleting] = useState<Board | null>(null);
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(async () => setBoards(await listBoards()), []);

  const run = async (action: () => Promise<unknown>) => {
    try {
      await action();
      setError(null);
    } catch (e) {
      setError(String(e));
    }
    try {
      await reload();
    } catch (e) {
      console.error(e);
    }
  };

  useEffect(() => {
    void reload().catch(console.error);
  }, [reload]);

  const move = (index: number, delta: number) => {
    const ids = boards.map((b) => b.id);
    const [id] = ids.splice(index, 1);
    ids.splice(index + delta, 0, id);
    void run(() => reorderBoards(ids));
  };

  const commitRename = () => {
    if (!renaming) return;
    const name = renaming.name.trim();
    const board = boards.find((b) => b.id === renaming.id);
    setRenaming(null);
    if (name && board && name !== board.name) void run(() => renameBoard(board.id, name));
  };

  return (
    <section className="settings-section" aria-labelledby="boards-title">
      <h2 id="boards-title">Boards</h2>
      <p className="settings-hint">Deleting a board keeps its items in your history.</p>
      {error && (
        <p className="settings-error" role="alert">
          {error}
        </p>
      )}
      <ul className="settings-list">
        {boards.map((b, i) => (
          <li key={b.id} className="settings-list-row">
            {renaming?.id === b.id ? (
              <Input
                className="h-8 text-sm md:text-sm"
                aria-label={`New name for ${b.name}`}
                value={renaming.name}
                autoFocus
                onChange={(e) => setRenaming({ id: b.id, name: e.target.value })}
                onBlur={commitRename}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') commitRename();
                  if (e.key === 'Escape') setRenaming(null);
                }}
              />
            ) : (
              <span className="settings-board-name">
                {b.name}
                <span className="settings-hint"> · {b.itemCount}</span>
              </span>
            )}
            <span className="settings-button-row">
              {/* Pinned and Snippets can be renamed too: they are found by id, never by name. */}
              <Button
                type="button"
                variant="outline"
                size="sm"
                aria-label={`Rename ${b.name}`}
                onClick={() => setRenaming({ id: b.id, name: b.name })}
              >
                Rename
              </Button>
              <Button
                type="button"
                variant="outline"
                size="sm"
                aria-label={`Move ${b.name} up`}
                disabled={i === 0}
                onClick={() => move(i, -1)}
              >
                ↑
              </Button>
              <Button
                type="button"
                variant="outline"
                size="sm"
                aria-label={`Move ${b.name} down`}
                disabled={i === boards.length - 1}
                onClick={() => move(i, 1)}
              >
                ↓
              </Button>
              {!b.isSystem && (
                <Button
                  type="button"
                  variant="destructive"
                  size="sm"
                  aria-label={`Delete ${b.name}`}
                  onClick={() => setDeleting(b)}
                >
                  Delete
                </Button>
              )}
            </span>
          </li>
        ))}
      </ul>
      <Confirm
        open={deleting !== null}
        title={`Delete “${deleting?.name ?? ''}”?`}
        message="The board is removed; its items stay in your history."
        confirmLabel="Delete board"
        onConfirm={() => {
          if (!deleting) return;
          const id = deleting.id;
          setDeleting(null);
          void run(() => deleteBoard(id));
        }}
        onCancel={() => setDeleting(null)}
      />
    </section>
  );
}
