import { placeCard } from './placement';

const card = { width: 250, height: 120 };
const bounds = { width: 560, height: 480 };

describe('placeCard', () => {
  it('places the card below when it fits', () => {
    expect(placeCard({ left: 20, top: 10, width: 100, height: 30 }, card, bounds)).toEqual({ left: 6, top: 48 });
  });

  it('flips above when below does not fit', () => {
    const p = placeCard({ left: 20, top: 400, width: 100, height: 40 }, card, bounds);
    expect(p.top).toBe(400 - 8 - 120);
  });

  it('clamps to the right edge', () => {
    const p = placeCard({ left: 500, top: 10, width: 50, height: 30 }, card, bounds);
    expect(p.left).toBe(560 - 250 - 6);
  });
});
