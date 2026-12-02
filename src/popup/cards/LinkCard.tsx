import { imgUrl } from '../../api';
import type { ItemSummary } from '../../types';
import { GlobeIcon } from '../icons';

/** Favicon (or globe), page title (or domain), then domain + raw URL muted. */
export default function LinkCard({ item }: { item: ItemSummary }) {
  const url = item.preview.trim();
  const heading = item.title ?? item.domain ?? url;
  return (
    <>
      <div className="card-lead">
        <span className="tile">
          {item.hasFavicon ? (
            <img className="favicon" src={imgUrl('favicon', item.id)} alt="" draggable={false} />
          ) : (
            <GlobeIcon />
          )}
        </span>
      </div>
      <div className="card-body">
        <div className="line primary">{heading}</div>
        <div className="line secondary">
          {item.title && item.domain && <span className="domain">{item.domain}</span>}
          <span className="url">{url}</span>
        </div>
      </div>
    </>
  );
}
