import Hint from '@/components/Hint';
import { usePopupStore } from '../store';
import type { ItemKind, ItemSummary } from '../types';
import { fileLabel } from './cards/FileCard';
import { CodeIcon, ColorIcon, GlobeIcon, ImageIcon, JsonIcon, TextIcon, FileIcon } from './icons';
import { openMenu } from './menuActions';
import { SECRET_LABELS } from './secret';
import { pasteGuarded } from './useKeyboard';

const MAX_CHIP_CHARS = 24;
export const SHELF_MAX = 8;

const ICONS: Record<ItemKind, () => React.JSX.Element> = {
  text: TextIcon,
  link: GlobeIcon,
  code: CodeIcon,
  json: JsonIcon,
  image: ImageIcon,
  color: ColorIcon,
  file: FileIcon,
};

export const chipLabel = (item: ItemSummary) => {
  if (item.secret) return SECRET_LABELS[item.secret];
  // A file item shows its name (+ how many more), as the list does, not its full path.
  const raw =
    item.kind === 'file' && item.files
      ? fileLabel(item.files)
      : (item.title ?? (item.kind === 'image' ? 'Image' : item.preview.trim().split(/\r?\n/)[0]));
  return raw.length > MAX_CHIP_CHARS ? `${raw.slice(0, MAX_CHIP_CHARS - 1)}…` : raw;
};

/** Up to eight most-used items as compact chips. */
export default function FrequentShelf() {
  const frequent = usePopupStore((s) => s.frequent);
  const zone = usePopupStore((s) => s.zone);
  const focus = usePopupStore((s) => s.shelfIndex);
  if (frequent.length === 0) return null;
  const chips = frequent.slice(0, SHELF_MAX);
  return (
    <section className="strip" aria-label="Frequent">
      <span className="strip-label">Frequent</span>
      <div className="strip-items">
        {chips.map((item, i) => {
          const Icon = ICONS[item.kind] ?? TextIcon;
          return (
            <Hint key={item.id} label={item.secret ? SECRET_LABELS[item.secret] : (item.title ?? item.preview.trim())}>
              <button
                type="button"
                className="strip-chip"
                data-focused={zone === 'shelf' && i === Math.min(focus, chips.length - 1)}
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => void pasteGuarded(item.id, false)}
                onContextMenu={(e) => openMenu(e, item.id)}
              >
                <Icon />
                <span className="strip-chip-text">{chipLabel(item)}</span>
              </button>
            </Hint>
          );
        })}
      </div>
    </section>
  );
}
