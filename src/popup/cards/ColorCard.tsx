import type { ItemSummary } from '../../types';

/** 20 px swatch of the normalized color, plus the value as copied. */
export default function ColorCard({ item }: { item: ItemSummary }) {
  const value = item.preview.trim();
  return (
    <>
      <div className="card-lead">
        <span className="swatch-frame">
          <span className="swatch" style={{ background: item.color ?? value }} />
        </span>
      </div>
      <div className="card-body">
        <div className="line color-value">{value}</div>
      </div>
    </>
  );
}
