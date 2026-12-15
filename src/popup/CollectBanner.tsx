import { Button } from '@/components/ui/button';
import { setCollect } from '../api';
import { usePopupStore } from '../store';

/** Says what Combine copies is doing, under the search bar while it is on, with Stop. */
function bannerText(pieces: number): string {
  if (pieces === 0) return "Combining copies · copy text anywhere and it's added to one item";
  return `Combining copies · ${pieces} ${pieces === 1 ? 'copy' : 'copies'} joined into one item`;
}

export default function CollectBanner() {
  const { on, pieces } = usePopupStore((s) => s.collect);
  if (!on) return null;
  return (
    <div className="collect-banner" role="status">
      <span>{bannerText(pieces)}</span>
      <Button
        type="button"
        variant="outline"
        size="sm"
        className="h-6 px-2.5 text-xs border-primary/60"
        tabIndex={-1}
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => void setCollect(false).then((st) => usePopupStore.getState().setCollect(st))}
      >
        Stop
      </Button>
    </div>
  );
}
