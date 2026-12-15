import { Button } from '@/components/ui/button';
import { stopPasteQueue } from '../api';
import { usePopupStore } from '../store';

/** "Pasting one by one · 2 of 5 · Stop" strip under the search bar while a paste queue runs. */
export default function QueueBanner() {
  const { active, next, total } = usePopupStore((s) => s.queue);
  if (!active) return null;
  return (
    <div className="collect-banner queue-banner" role="status">
      <span>
        Pasting one by one · {next} of {total}
      </span>
      <Button
        type="button"
        variant="outline"
        size="sm"
        className="h-6 px-2.5 text-xs border-primary/60"
        tabIndex={-1}
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => void stopPasteQueue().catch((err) => console.warn('stop queue failed', err))}
      >
        Stop
      </Button>
    </div>
  );
}
