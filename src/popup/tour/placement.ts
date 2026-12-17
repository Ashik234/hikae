export interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Centered on the target, below it when it fits, else above; clamped to the bounds with `margin`. */
export function placeCard(
  target: Box,
  card: { width: number; height: number },
  bounds: { width: number; height: number },
  margin = 6,
  gap = 8,
): { left: number; top: number } {
  const clamp = (v: number, size: number, max: number) => Math.max(margin, Math.min(v, max - size - margin));
  const below = target.top + target.height + gap;
  const top = below + card.height + margin <= bounds.height ? below : target.top - gap - card.height;
  return { left: clamp(target.left + (target.width - card.width) / 2, card.width, bounds.width), top: clamp(top, card.height, bounds.height) };
}
