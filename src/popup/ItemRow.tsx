import { memo } from 'react';
import Hint from '@/components/Hint';
import { relativeTime } from '../lib/time';
import type { ItemKind, ItemSummary } from '../types';
import CodeCard from './cards/CodeCard';
import { usePopupStore } from '../store';
import { appName, filterByApp, openMenu } from './menuActions';
import { pasteGuarded } from './useKeyboard';
import ColorCard from './cards/ColorCard';
import FileCard from './cards/FileCard';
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
  file: FileCard,
};

export interface ItemRowProps {
  item: ItemSummary;
  index: number;
  /** 1–9 for the first nine visible rows. */
  hint: number | null;
  selected: boolean;
  /** 1-based position in the multi-selection, or null when not picked. */
  order: number | null;
  /** Offset from the top of the list, px. */
  top: number;
  onSelect(index: number): void;
}

function ItemRow({ item, index, hint, selected, order, top, onSelect }: ItemRowProps) {
  // A secret never reaches a card that reads item text.
  const Card = item.secret ? SecretCard : (CARDS[item.kind] ?? TextCard);
  return (
    <div
      id={`item-${item.id}`}
      role="option"
      data-tour={index === 0 ? 'row' : undefined}
      aria-selected={selected}
      className={`row kind-${item.kind}${order !== null ? ' picked' : ''}`}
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
        if (e.ctrlKey || e.metaKey) usePopupStore.getState().toggleMulti(item.id);
      }}
    >
      {order !== null && (
        <span className="row-badge" aria-label={`Picked ${order}`}>
          {order}
        </span>
      )}
      <span className="row-hint" aria-hidden="true">
        {hint ?? ''}
      </span>
      <Card item={item} />
      <div className="row-meta">
        <span className="row-when">
          <time dateTime={new Date(item.lastCopiedAt).toISOString()}>{relativeTime(item.lastCopiedAt)}</time>
          {item.copyCount > 1 && (
            <Hint label={`Copied ${item.copyCount} times`}>
              <span className="row-copies">{`×${item.copyCount}`}</span>
            </Hint>
          )}
        </span>
        {item.sourceApp && (
          // A plain span, not a button: the row is already an option, and nothing interactive nests in one.
          <Hint label={`Show only from ${appName(item.sourceApp)}`}>
            <span
              className="row-app"
              onMouseDown={(e) => {
                e.preventDefault();
                e.stopPropagation();
              }}
              onDoubleClick={(e) => e.stopPropagation()}
              onClick={(e) => {
                e.stopPropagation();
                filterByApp(item.sourceApp!);
              }}
            >
              {appName(item.sourceApp)}
            </span>
          </Hint>
        )}
      </div>
    </div>
  );
}

export default memo(ItemRow);
