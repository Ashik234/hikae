import type { ItemSummary } from '../../types';
import { TextIcon } from '../icons';

/** Plain text: the first two lines (a long single line wraps into the second). */
export default function TextCard({ item }: { item: ItemSummary }) {
  const text = item.preview.trim().split(/\r?\n/).slice(0, 2).join('\n');
  return (
    <>
      <div className="card-lead">
        <span className="tile">
          <TextIcon />
        </span>
      </div>
      <div className="card-body">
        <div className="line clamp-2 text-lines">{text}</div>
      </div>
    </>
  );
}
