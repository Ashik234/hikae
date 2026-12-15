import { useRef } from 'react';
import { PANEL_DEFAULT, PANEL_MIN } from './panelWidth';

/**
 * Drag handle on the text panel's left edge. Dragging left widens the panel. The popup's search
 * box keeps focus throughout, so it takes no tab stop and never grabs focus itself.
 */
export default function PanelGrip(props: {
  width: number;
  /** Upper bound shown to assistive tech (half the viewer). */
  max?: number;
  onResize(px: number): void;
  onCommit(px: number): void;
}) {
  const { width, max, onResize, onCommit } = props;
  // Set only while a drag is live; `last` is the newest width it reported.
  const drag = useRef<{ startX: number; startWidth: number; last: number; moved: boolean } | null>(null);

  const end = () => {
    const d = drag.current;
    drag.current = null; // pointerup, pointercancel and lostpointercapture all land here: commit once
    if (d?.moved) onCommit(d.last);
  };

  return (
    <div
      className="viewer-grip"
      role="separator"
      aria-orientation="vertical"
      aria-label="Resize text panel"
      aria-valuenow={width}
      aria-valuemin={PANEL_MIN}
      aria-valuemax={max}
      onMouseDown={(e) => e.preventDefault()}
      onPointerDown={(e) => {
        if (e.pointerType !== 'mouse') return; // mouse-only: touch and pen never resize
        e.preventDefault();
        drag.current = { startX: e.clientX, startWidth: width, last: width, moved: false };
        try {
          e.currentTarget.setPointerCapture?.(e.pointerId);
        } catch {
          // Capture is a nicety; the drag still works while the pointer stays over the grip.
        }
      }}
      onPointerMove={(e) => {
        const d = drag.current;
        if (!d) return;
        d.moved = true;
        d.last = d.startWidth + (d.startX - e.clientX);
        onResize(d.last);
      }}
      onPointerUp={end}
      onPointerCancel={end}
      onLostPointerCapture={end}
      onDoubleClick={() => {
        drag.current = null;
        onResize(PANEL_DEFAULT);
        onCommit(PANEL_DEFAULT);
      }}
    />
  );
}
