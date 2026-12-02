import type { Ref } from 'react';
import { usePopupStore } from '../store';
import FilterChips from './FilterChips';
import { LIST_ID } from './ItemList';

/** The 控 seal, the search field and the filter chips. */
export default function SearchBar({ inputRef }: { inputRef: Ref<HTMLInputElement> }) {
  const query = usePopupStore((s) => s.query);
  const setQuery = usePopupStore((s) => s.setQuery);
  const activeId = usePopupStore((s) => s.items[s.selected]?.id);
  return (
    <div className="search">
      <span className="seal" aria-hidden="true">
        控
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
    </div>
  );
}
