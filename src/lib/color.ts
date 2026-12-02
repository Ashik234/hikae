/** A CSS color safe to use as a background: only the normalized `item.color`, and only if valid. */
export function swatchColor(color: string | null): string | undefined {
  if (!color) return undefined;
  if (typeof CSS === 'undefined' || typeof CSS.supports !== 'function') return color;
  return CSS.supports('color', color) ? color : undefined;
}
