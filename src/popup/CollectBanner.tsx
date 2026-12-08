import { setCollect } from '../api';
import { usePopupStore } from '../store';

/** "Collecting · N pieces · Stop" strip under the search bar while Collect mode is on. */
export default function CollectBanner() {
  const { on, pieces } = usePopupStore((s) => s.collect);
  if (!on) return null;
  return (
    <div className="collect-banner" role="status">
      <span>
        Collecting · {pieces} {pieces === 1 ? 'piece' : 'pieces'}
      </span>
      <button
        type="button"
        className="collect-stop"
        tabIndex={-1}
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => void setCollect(false).then((st) => usePopupStore.getState().setCollect(st))}
      >
        Stop
      </button>
    </div>
  );
}
