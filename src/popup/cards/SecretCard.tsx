import { usePopupStore } from '../../store';
import type { ItemSummary } from '../../types';
import { TextIcon } from '../icons';
import { minutesLeft, SECRET_LABELS, SECRET_MASK } from '../secret';

/**
 * A secret of any text kind. Never reads item text, title or domain, so the real value
 * stays out of the DOM.
 */
export default function SecretCard({ item }: { item: ItemSummary }) {
  usePopupStore((s) => s.clock); // re-render on the minute tick so the expiry text stays current
  const label = item.secret ? SECRET_LABELS[item.secret] : SECRET_LABELS.token;
  return (
    <>
      <div className="card-lead">
        <span className="tile">
          <TextIcon />
        </span>
      </div>
      <div className="card-body">
        <div className="line primary secret-mask">{SECRET_MASK}</div>
        <div className="line secondary">
          <span className="secret-label">{label}</span>
          {item.expiresAt !== null && (
            <span className="secret-expiry">deletes in {minutesLeft(item.expiresAt, Date.now())} min</span>
          )}
        </div>
      </div>
    </>
  );
}
