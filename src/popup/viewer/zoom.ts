/** Pure zoom maths. A view maps an image point p to the screen point p * scale + (tx, ty). */
export interface View {
  scale: number;
  tx: number;
  ty: number;
}

export const ZOOM_STEP = 1.25;
export const MAX_SCALE = 8;

/** The scale at which the whole image fits `box`; never above 100%. */
export function fitScale(img: { w: number; h: number }, box: { w: number; h: number }): number {
  if (img.w <= 0 || img.h <= 0) return 1;
  return Math.min(box.w / img.w, box.h / img.h, 1);
}

/** The centred view at `scale`. */
export function centeredView(img: { w: number; h: number }, box: { w: number; h: number }, scale: number): View {
  return { scale, tx: (box.w - img.w * scale) / 2, ty: (box.h - img.h * scale) / 2 };
}

/** Zooms by `factor`, keeping the image point under `at` where it is; the scale is clamped. */
export function zoomAt(
  v: View,
  factor: number,
  at: { x: number; y: number },
  minScale: number,
  maxScale = MAX_SCALE,
): View {
  const scale = Math.min(maxScale, Math.max(minScale, v.scale * factor));
  const px = (at.x - v.tx) / v.scale;
  const py = (at.y - v.ty) / v.scale;
  return { scale, tx: at.x - px * scale, ty: at.y - py * scale };
}

/**
 * Keeps a panned view on screen: where the scaled image is larger than `stage` on an axis, no gap may
 * open between an image edge and the stage edge; where it is smaller, it is centred. Pan only (not zoom).
 */
export function clampPan(
  view: View,
  img: { w: number; h: number },
  stage: { w: number; h: number },
): View {
  const axis = (t: number, image: number, box: number) => {
    const size = image * view.scale;
    return size > box ? Math.min(0, Math.max(box - size, t)) : (box - size) / 2;
  };
  return { scale: view.scale, tx: axis(view.tx, img.w, stage.w), ty: axis(view.ty, img.h, stage.h) };
}
