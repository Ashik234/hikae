import { useEffect, useMemo, useRef } from 'react';
import { imgUrl } from '../../api';
import { usePopupStore } from '../../store';
import type { ItemSummary } from '../../types';

/** Keeps focus where it is (the viewer has no focusable controls; keys go to the window). */
export const keepFocus = (e: React.MouseEvent) => e.preventDefault();

/** The image items of the current list, the viewed one highlighted; a click jumps to it. */
export default function ThumbStrip({ items, currentId }: { items: ItemSummary[]; currentId: number }) {
  const images = useMemo(() => items.filter((i) => i.kind === 'image'), [items]);
  const openViewer = usePopupStore((s) => s.openViewer);
  const flipViewer = usePopupStore((s) => s.flipViewer);
  const currentRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    // jsdom has no scrollIntoView.
    currentRef.current?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
  }, [currentId, images]);

  return (
    <div className="viewer-strip">
      <button
        type="button"
        className="viewer-strip-arrow"
        aria-label="Previous image"
        onMouseDown={keepFocus}
        onClick={() => flipViewer(-1)}
      >
        ◀
      </button>
      <ul className="viewer-thumbs" aria-label="Images">
        {images.map((item, i) => {
          const current = item.id === currentId;
          return (
            <li key={item.id}>
              <button
                type="button"
                ref={current ? currentRef : undefined}
                className="viewer-thumb"
                aria-label={`Image ${i + 1} of ${images.length}`}
                aria-current={current ? 'true' : undefined}
                onMouseDown={keepFocus}
                onClick={() => openViewer(item.id)}
              >
                <img src={imgUrl('thumb', item.id)} alt="" loading="lazy" draggable={false} />
              </button>
            </li>
          );
        })}
      </ul>
      <button
        type="button"
        className="viewer-strip-arrow"
        aria-label="Next image"
        onMouseDown={keepFocus}
        onClick={() => flipViewer(1)}
      >
        ▶
      </button>
    </div>
  );
}
