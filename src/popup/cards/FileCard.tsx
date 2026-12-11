import type { FileSummary, ItemSummary } from '../../types';
import { FileIcon } from '../icons';

/** "report.pdf", or "report.pdf + 2 more" when the item keeps several paths. */
export function fileLabel(f: FileSummary): string {
  return f.count > 1 ? `${f.firstName} + ${f.count - 1} more` : f.firstName;
}

/** File icon, the first name (+ how many more), then its folder muted. */
export default function FileCard({ item }: { item: ItemSummary }) {
  const f = item.files;
  return (
    <>
      <div className="card-lead">
        <span className="tile">
          <FileIcon />
        </span>
      </div>
      <div className="card-body">
        <div className="line primary">{f ? fileLabel(f) : 'Files'}</div>
        {f && <div className="line secondary">{f.firstFolder}</div>}
      </div>
    </>
  );
}
