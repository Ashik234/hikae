import { useEffect } from 'react';
import { usePopupStore } from '../store';

const NOTE_MS = 1500;

/** A small note at the bottom of the popup; it clears itself after a moment. */
export default function PopupNote() {
  const note = usePopupStore((s) => s.note);
  useEffect(() => {
    if (!note) return;
    const timer = setTimeout(() => usePopupStore.getState().clearNote(), NOTE_MS);
    return () => clearTimeout(timer);
  }, [note]);
  if (!note) return null;
  return (
    <div className="popup-note" role="status">
      {note.text}
    </div>
  );
}
