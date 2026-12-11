import type { Ref } from 'react';
import { setCollect } from '../api';
import { usePopupStore } from '../store';
import FilterChips from './FilterChips';
import { LIST_ID } from './ItemList';
import Tooltip from './Tooltip';
import { openSettingsFromPopup } from './useKeyboard';

/** The 控 seal, the search field and the filter chips. */
export default function SearchBar({ inputRef }: { inputRef: Ref<HTMLInputElement> }) {
  const query = usePopupStore((s) => s.query);
  const setQuery = usePopupStore((s) => s.setQuery);
  const collecting = usePopupStore((s) => s.collect.on);
  const activeId = usePopupStore((s) => s.items[s.selected]?.id);
  return (
    <div className="search" data-tauri-drag-region>
      <span className="seal" aria-hidden="true" data-tauri-drag-region>
        <svg viewBox="154 154 716 716" width="17" height="17" fill="currentColor">
          <path d="M381.2 808.1 387.1 828.9H850.4C860.8 828.9 868.2 825.2 870.4 817C840 787.4 786.6 745.1 786.6 745.1L740.7 808.1H666.6V613.2H814.8C825.2 613.2 832.6 609.5 834.8 601.3C805.2 573.2 755.5 532.4 755.5 532.4L711 591.7H438.2L444.2 613.2H581.3V808.1ZM153.6 522.7 189.2 621.3C198.1 617.6 205.5 610.2 207.7 599.8L250 573.9V754.8C250 763.7 247 766.6 235.1 766.6C222.5 766.6 162.5 762.9 162.5 762.9V773.3C193.6 779.2 207 787.4 216.6 800.7C225.5 813.3 228.5 833.3 230.7 860.8C321.1 851.9 332.2 819.3 332.2 760.7V521.3C369.3 496.1 399.7 474.6 422.7 457.5L419.7 450.1L332.2 475.3V360.4H381.9C384.9 384.1 413.8 399.7 443.4 380.4C470.1 363.4 482 332.2 481.2 295.9H517.6C515.3 386.4 505.7 470.9 390.1 541.3L399 551.7C561.3 490.9 587.2 400.4 594.7 295.9H635.4V450.1C635.4 496.1 644.3 511.6 702.1 511.6H748.1C832.6 511.6 857.1 498.3 857.1 469.4C857.1 455.3 852.6 446.4 834.1 438.2L831.9 378.2H823.7C814.1 405.6 805.2 430.1 800 437.5C796.3 442 791.8 443.4 785.9 443.4C780 444.2 768.8 444.2 756.2 444.2H724.4C711 444.2 709.5 441.2 709.5 433.1V295.9H758.5L748.8 372.3L757 376C781.4 359.7 820 330 842.2 312.2C857.1 311.5 864.5 309.3 870.4 303.3L796.3 232.2L753.3 274.4H663.6V204C683.6 201 688.8 193.6 689.5 184L581.3 175.1V274.4H479C476.8 260.3 473.1 244.8 467.2 229.9H457.5C453.1 271.5 424.9 305.6 406.4 318.2L369.3 277.4L333.7 339.7H332.2V195.1C350.8 192.1 358.2 184.7 359.7 173.6L250 163.2V339.7H164L169.9 360.4H250V498.3C207.7 509.4 173.6 518.3 153.6 522.7Z" />
        </svg>
      </span>
      <input
        ref={inputRef}
        className="search-input"
        type="text"
        role="combobox"
        aria-label="Search"
        aria-expanded="true"
        aria-controls={LIST_ID}
        aria-autocomplete="list"
        aria-activedescendant={activeId !== undefined ? `item-${activeId}` : undefined}
        placeholder="Search history"
        spellCheck={false}
        autoComplete="off"
        autoFocus
        value={query}
        onChange={(e) => setQuery(e.target.value)}
      />
      <FilterChips />
      <Tooltip label="Join the next text copies into one item">
        <button
          type="button"
          className="collect-btn"
          aria-pressed={collecting}
          tabIndex={-1}
          // Must not pull focus out of the search box.
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => void setCollect(!collecting).then((st) => usePopupStore.getState().setCollect(st))}
        >
          Combine copies
        </button>
      </Tooltip>
      {/* Not a drag region and out of the Tab zones (reach it with Ctrl+, or the mouse). */}
      <Tooltip label="Open settings" keys={['Ctrl', ',']}>
        <button
          type="button"
          className="gear"
          aria-label="Settings"
          tabIndex={-1}
          onClick={() => void openSettingsFromPopup()}
        >
          <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            <circle cx="12" cy="12" r="3" />
            <path d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9 7 7M17 17l2.1 2.1M4.9 19.1 7 17M17 7l2.1-2.1" />
            <circle cx="12" cy="12" r="6.5" />
          </svg>
        </button>
      </Tooltip>
    </div>
  );
}
