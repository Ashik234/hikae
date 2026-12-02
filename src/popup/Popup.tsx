import { usePopupStore } from '../store';

// Placeholder; Task 18 replaces this with the real popup.
export default function Popup() {
  const query = usePopupStore((s) => s.query);
  const setQuery = usePopupStore((s) => s.setQuery);
  return <input type="search" aria-label="Search" value={query} onChange={(e) => setQuery(e.target.value)} />;
}
