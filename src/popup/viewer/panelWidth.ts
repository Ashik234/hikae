export const PANEL_DEFAULT = 340;
export const PANEL_MIN = 260;

/** The text panel's width in px: at least 260, at most half the viewer (no cap while that is unknown). */
export function clampPanelWidth(px: number | null, viewerWidth: number): number {
  const want = px ?? PANEL_DEFAULT;
  const capped = viewerWidth > 0 ? Math.min(want, Math.floor(viewerWidth / 2)) : want;
  return Math.max(PANEL_MIN, capped);
}
