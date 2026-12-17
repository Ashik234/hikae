import { usePopupStore } from '../store';
import type { Filter } from '../types';

const FILTERS: Array<[Filter, string]> = [
  ['all', 'All'],
  ['links', 'Links'],
  ['images', 'Images'],
  ['code', 'Code'],
  ['colors', 'Colors'],
  ['files', 'Files'],
];

export default function FilterChips() {
  const filter = usePopupStore((s) => s.filter);
  const setFilter = usePopupStore((s) => s.setFilter);
  return (
    <div className="chips" data-tour="chips" role="group" aria-label="Filter">
      {FILTERS.map(([value, label]) => (
        <button
          key={value}
          type="button"
          className="chip"
          aria-pressed={filter === value}
          tabIndex={-1}
          // Clicking a chip must not pull focus out of the search box.
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => setFilter(value)}
        >
          {label}
        </button>
      ))}
    </div>
  );
}
