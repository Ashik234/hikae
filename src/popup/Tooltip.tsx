import {
  cloneElement,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type MouseEvent,
  type ReactElement,
} from 'react';
import { createPortal } from 'react-dom';
import '../styles/overlays.css';

/** How long the pointer rests on the control before the tooltip shows. */
export const TOOLTIP_DELAY_MS = 400;
/** Gap between the control and the tooltip, and the least distance to the window edge. */
const GAP_PX = 6;
const EDGE_PX = 8;

type ChildProps = {
  onMouseEnter?: (e: MouseEvent<HTMLElement>) => void;
  onMouseLeave?: (e: MouseEvent<HTMLElement>) => void;
  onMouseDown?: (e: MouseEvent<HTMLElement>) => void;
  'aria-describedby'?: string;
};

/**
 * A styled tooltip for a single control, shown below it after a short hover and hidden on
 * leave or press. `keys` are drawn as keycaps, like the footer's shortcut hints. Use it in
 * place of a `title` attribute: the native one is slow, unstyled and ignores the theme.
 */
export default function Tooltip({
  label,
  keys,
  children,
}: {
  label: string;
  keys?: string[];
  children: ReactElement<ChildProps>;
}) {
  const id = useId();
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const [open, setOpen] = useState(false);
  const timer = useRef<number | undefined>(undefined);
  const tipRef = useRef<HTMLDivElement>(null);

  const clear = () => window.clearTimeout(timer.current);
  const hide = () => {
    clear();
    setOpen(false);
  };
  useEffect(() => clear, []);

  // Place it under the control, centred, but never past the window's edges.
  useLayoutEffect(() => {
    const tip = tipRef.current;
    if (!open || !anchor || !tip) return;
    const a = anchor.getBoundingClientRect();
    const width = tip.offsetWidth;
    const centred = a.left + a.width / 2 - width / 2;
    const left = Math.max(EDGE_PX, Math.min(centred, window.innerWidth - EDGE_PX - width));
    tip.style.left = `${Math.round(left)}px`;
    tip.style.top = `${Math.round(a.bottom + GAP_PX)}px`;
  }, [open, anchor]);

  const own = children.props;
  const child = cloneElement(children, {
    onMouseEnter: (e: MouseEvent<HTMLElement>) => {
      own.onMouseEnter?.(e);
      const target = e.currentTarget;
      clear();
      timer.current = window.setTimeout(() => {
        setAnchor(target);
        setOpen(true);
      }, TOOLTIP_DELAY_MS);
    },
    onMouseLeave: (e: MouseEvent<HTMLElement>) => {
      own.onMouseLeave?.(e);
      hide();
    },
    onMouseDown: (e: MouseEvent<HTMLElement>) => {
      own.onMouseDown?.(e);
      hide();
    },
    'aria-describedby': open ? id : own['aria-describedby'],
  });

  return (
    <>
      {child}
      {open &&
        createPortal(
          <div ref={tipRef} id={id} role="tooltip" className="tooltip">
            <span>{label}</span>
            {keys && keys.length > 0 && (
              <span className="tooltip-keys">
                {keys.map((k) => (
                  <kbd key={k}>{k}</kbd>
                ))}
              </span>
            )}
          </div>,
          document.body,
        )}
    </>
  );
}
