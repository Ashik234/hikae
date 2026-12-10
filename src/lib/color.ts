/** A CSS color safe to use as a background: only the normalized `item.color`, and only if valid. */
export function swatchColor(color: string | null): string | undefined {
  if (!color) return undefined;
  if (typeof CSS === 'undefined' || typeof CSS.supports !== 'function') return color;
  return CSS.supports('color', color) ? color : undefined;
}

// Colour text conversion; a port of src-tauri/src/colorfmt.rs (same rules, same outputs).

export type Rgba = { r: number; g: number; b: number; a: number };

const byte = (v: number) => Math.min(255, Math.max(0, Math.round(v)));

const FLOAT = /^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/;

/** A finite number; `inf` / `nan` / hex / empty give null. */
function num(p: string): number | null {
  if (!FLOAT.test(p)) return null;
  const v = Number(p);
  return Number.isFinite(v) ? v : null;
}

function channel(p: string): number | null {
  if (p.endsWith('%')) {
    const n = num(p.slice(0, -1));
    return n === null ? null : byte((n * 255) / 100); // not n * 2.55: 50% must be exactly 127.5
  }
  const n = num(p);
  return n === null ? null : byte(n);
}

function alpha(p: string): number | null {
  const n = p.endsWith('%') ? num(p.slice(0, -1)) : num(p);
  if (n === null) return null;
  const v = p.endsWith('%') ? n / 100 : n;
  return Math.min(1, Math.max(0, v)) + 0; // + 0 turns -0 into 0
}

function pct(p: string): number | null {
  const n = num(p.endsWith('%') ? p.slice(0, -1) : p);
  return n === null ? null : Math.min(1, Math.max(0, n / 100));
}

/** Same splitter as detect.rs `color_func_parts`. */
function colorFuncParts(t: string): { isRgb: boolean; parts: string[] } | null {
  const lower = t.toLowerCase();
  let isRgb: boolean;
  let inner: string;
  const rgbPre = ['rgba(', 'rgb('].find((p) => lower.startsWith(p));
  const hslPre = ['hsla(', 'hsl('].find((p) => lower.startsWith(p));
  if (rgbPre) {
    isRgb = true;
    inner = lower.slice(rgbPre.length);
  } else if (hslPre) {
    isRgb = false;
    inner = lower.slice(hslPre.length);
  } else return null;
  if (!inner.endsWith(')')) return null;
  const parts = inner.slice(0, -1).split(/[,/\s]+/).filter((p) => p !== '');
  return parts.length >= 3 && parts.length <= 4 ? { isRgb, parts } : null;
}

export function parseColor(s: string): Rgba | null {
  const t = s.trim();
  if (t.startsWith('#')) {
    const hex = t.slice(1);
    if (![3, 4, 6, 8].includes(hex.length) || !/^[0-9a-fA-F]+$/.test(hex)) return null;
    const d = [...hex].map((c) => parseInt(c, 16));
    let v: number[];
    if (d.length <= 4) v = [0, 1, 2, 3].map((i) => (i < d.length ? d[i] * 17 : 255));
    else v = [0, 1, 2, 3].map((i) => (i * 2 < d.length ? d[i * 2] * 16 + d[i * 2 + 1] : 255));
    return { r: v[0], g: v[1], b: v[2], a: v[3] / 255 };
  }
  const f = colorFuncParts(t);
  if (!f) return null;
  const { isRgb, parts } = f;
  let a = 1;
  if (parts.length > 3) {
    const pa = alpha(parts[3]);
    if (pa === null) return null;
    a = pa;
  }
  if (isRgb) {
    const r = channel(parts[0]);
    const g = channel(parts[1]);
    const b = channel(parts[2]);
    return r === null || g === null || b === null ? null : { r, g, b, a };
  }
  const hn = num(parts[0].endsWith('deg') ? parts[0].slice(0, -3) : parts[0]);
  if (hn === null) return null;
  const h = ((hn % 360) + 360) % 360;
  const s2 = pct(parts[1]);
  const l = pct(parts[2]);
  if (s2 === null || l === null) return null;
  const c = (1 - Math.abs(2 * l - 1)) * s2;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = l - c / 2;
  const sector = Math.trunc(h / 60);
  const [r, g, b] =
    sector === 0 ? [c, x, 0] : sector === 1 ? [x, c, 0] : sector === 2 ? [0, c, x] : sector === 3 ? [0, x, c] : sector === 4 ? [x, 0, c] : [c, 0, x];
  return { r: byte((r + m) * 255), g: byte((g + m) * 255), b: byte((b + m) * 255), a };
}

/** Alpha rounded to 2 decimals (half away from zero; values are non-negative); shared by every output. */
const alpha2 = (a: number) => Math.round(a * 100) / 100;

/** Alpha text with trailing zeros dropped; null when it rounds to fully opaque. */
function alphaText(a: number): string | null {
  const r = alpha2(a);
  if (r >= 1) return null;
  return r.toFixed(2).replace(/0+$/, '').replace(/\.$/, '');
}

const hex2 = (n: number) => n.toString(16).toUpperCase().padStart(2, '0');

export function toHex(c: Rgba): string {
  const base = `#${hex2(c.r)}${hex2(c.g)}${hex2(c.b)}`;
  return alpha2(c.a) >= 1 ? base : base + hex2(byte(c.a * 255));
}

export function toRgb(c: Rgba): string {
  const a = alphaText(c.a);
  return a === null ? `rgb(${c.r}, ${c.g}, ${c.b})` : `rgba(${c.r}, ${c.g}, ${c.b}, ${a})`;
}

export function toHsl(c: Rgba): string {
  const r = c.r / 255;
  const g = c.g / 255;
  const b = c.b / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const d = max - min;
  const l = (max + min) / 2;
  let h = 0;
  let s = 0;
  if (d !== 0) {
    s = d / (1 - Math.abs(2 * l - 1));
    if (max === r) h = ((((g - b) / d) % 6) + 6) % 6;
    else if (max === g) h = (b - r) / d + 2;
    else h = (r - g) / d + 4;
    h *= 60;
  }
  const hh = ((Math.round(h) % 360) + 360) % 360;
  const ss = Math.round(s * 100);
  const ll = Math.round(l * 100);
  const a = alphaText(c.a);
  return a === null ? `hsl(${hh}, ${ss}%, ${ll}%)` : `hsla(${hh}, ${ss}%, ${ll}%, ${a})`;
}

function luminance(r: number, g: number, b: number): number {
  const lin = (v: number) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

/** WCAG contrast ratio against white or black; alpha composites over that background. Unrounded. */
export function contrastRatio(c: Rgba, bg: 'white' | 'black'): number {
  const base = bg === 'white' ? 255 : 0;
  const mix = (v: number) => v * c.a + base * (1 - c.a);
  const l = luminance(mix(c.r), mix(c.g), mix(c.b));
  const lb = bg === 'white' ? 1 : 0;
  return (Math.max(l, lb) + 0.05) / (Math.min(l, lb) + 0.05);
}

/**
 * The ratio as shown, `4.478` -> `4.4`: truncated to one decimal, never rounded up, so the number
 * never reaches a threshold (3, 4.5, 7) that its badge from `wcagBadge` did not.
 */
export function ratioText(ratio: number): string {
  return (Math.floor(ratio * 10) / 10).toFixed(1);
}

export function wcagBadge(ratio: number): 'AAA' | 'AA' | 'AA large' | 'Fail' {
  if (ratio >= 7) return 'AAA';
  if (ratio >= 4.5) return 'AA';
  if (ratio >= 3) return 'AA large';
  return 'Fail';
}
