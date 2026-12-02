import { imgUrl } from '../../api';
import type { ItemSummary } from '../../types';

/** 48×48 thumbnail; OCR text when there is some, otherwise `Screenshot · W×H`. */
export default function ImageCard({ item }: { item: ItemSummary }) {
  const ocr = item.preview.trim();
  const size = item.imageSize ? ` · ${item.imageSize[0]}×${item.imageSize[1]}` : '';
  return (
    <>
      <div className="card-lead">
        <img className="thumb" src={imgUrl('thumb', item.id)} alt="" draggable={false} />
      </div>
      <div className="card-body">
        {ocr ? (
          <div className="line clamp-2">{ocr}</div>
        ) : (
          <div className="line secondary">{`Screenshot${size}`}</div>
        )}
      </div>
    </>
  );
}
