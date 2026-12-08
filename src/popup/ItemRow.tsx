import { memo } from 'react';
import { relativeTime } from '../lib/time';
import type { ItemKind, ItemSummary } from '../types';
import CodeCard from './cards/CodeCard';
import { openMenu } from './menuActions';
import { pasteGuarded } from './useKeyboard';
import ColorCard from './cards/ColorCard';
import ImageCard from './cards/ImageCard';
import LinkCard from './cards/LinkCard';
import SecretCard from './cards/SecretCard';
import TextCard from './cards/TextCard';

const CARDS: Record<ItemKind, (p: { item: ItemSummary }) => React.JSX.Element> = {
  link: LinkCard,
  color: ColorCard,
  code: CodeCard,
  json: CodeCard,
  image: ImageCard,
  text: TextCard,
};

/** `chrome.exe` → `chrome`. */
const appName = (exe: string) => exe.replace(/\.exe$/i, '');

export interface ItemRowProps {
  item: ItemSummary;
  index: number;
  /** 1–9 for the first nine visible rows. */
  hint: number | null;
  selected: boolean;
  /** Offset from the top of the list, px. */
  top: number;
  onSelect(index: number): void;
}

function ItemRow({ item, index, hint, selected, top, onSelect }: ItemRowProps) {
  // A secret never reaches a card that reads item text.
  const Card = item.secret ? SecretCard : (CARDS[item.kind] ?? TextCard);
  return (
    <div
      id={`item-${item.id}`}
      role="option"
      aria-selected={selected}
      className={`row kind-${item.kind}`}
      style={{ transform: `translateY(${top}px)` }}
      onContextMenu={(e) => {
        onSelect(index);
        openMenu(e, item.id);
      }}
      onDoubleClick={() => void pasteGuarded(item.id, false)}
      // Keep focus in the search box; selection only.
      onMouseDown={(e) => {
        e.preventDefault();
        onSelect(index);
      }}
    >
      <span className="row-hint" aria-hidden="true">
        {hint ?? ''}
      </span>
      <Card item={item} />
      <div className="row-meta">
        <time dateTime={new Date(item.lastCopiedAt).toISOString()}>{relativeTime(item.lastCopiedAt)}</time>
        {item.sourceApp && <span className="row-app">{appName(item.sourceApp)}</span>}
      </div>
    </div>
  );
}

export default memo(ItemRow);
