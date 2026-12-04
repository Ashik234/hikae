import { useState } from 'react';
import { imgUrl } from '../../api';
import type { ItemDetail, ItemSummary } from '../../types';

export interface ZoomLayerProps {
  item: ItemSummary;
  /** Detail of `item` once loaded (carries `ocrWords`), else null. */
  detail: ItemDetail | null;
  /** The search query from when the viewer opened. */
  query: string;
}

/**
 * The image area of the viewer. For now it shows the image at "fit" (never above 100%);
 * zoom, pan and search-hit boxes replace this placeholder.
 */
export default function ZoomLayer({ item }: ZoomLayerProps) {
  // Keyed by id, so a flip shows the loading state again until the new image arrives.
  const [loadedId, setLoadedId] = useState<number | null>(null);
  const [failedId, setFailedId] = useState<number | null>(null);
  const failed = failedId === item.id;
  return (
    <div className="viewer-stage">
      <img
        key={item.id}
        className="viewer-image"
        src={imgUrl('full', item.id)}
        alt=""
        draggable={false}
        onLoad={() => setLoadedId(item.id)}
        onError={() => setFailedId(item.id)}
      />
      {loadedId !== item.id && !failed && (
        <div className="viewer-note" role="status">
          Loading…
        </div>
      )}
      {failed && <div className="viewer-note">This image can’t be shown.</div>}
    </div>
  );
}
