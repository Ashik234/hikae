"""Generate the Hikae 控 seal logo and tray icons from the Noto Serif JP Bold glyph.

Usage: python -I assets/logo/make_logo.py <path-to-NotoSerifJP-Bold.otf>
Requires fontTools (pip install fonttools). The font is not committed (SIL OFL 1.1,
see THIRD_PARTY_NOTICES.md); the glyph outline is baked into the SVG output.
"""
import sys
from pathlib import Path

from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

CODEPOINT = 0x63A7  # 控
VERMILION = "#D2402F"
WASHI = "#F4E9DC"
OUT = Path(__file__).resolve().parent


def glyph_path(font_path, box, fill_ratio):
    """Path data of the glyph, y-flipped, scaled so its longer side is fill_ratio * box, centred."""
    font = TTFont(font_path)
    gs = font.getGlyphSet()
    name = font.getBestCmap()[CODEPOINT]
    bp = BoundsPen(gs)
    gs[name].draw(bp)
    x0, y0, x1, y1 = bp.bounds
    s = fill_ratio * box / max(x1 - x0, y1 - y0)
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    half = box / 2
    # (x, y) -> (s*(x-cx)+half, -s*(y-cy)+half): flips Y and centres on the box.
    matrix = (s, 0, 0, -s, half - s * cx, half + s * cy)
    pen = SVGPathPen(gs, ntos=lambda v: f"{v:.1f}".rstrip("0").rstrip("."))
    gs[name].draw(TransformPen(pen, matrix))
    return pen.getCommands()


def svg(size, body):
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" '
        f'viewBox="0 0 {size} {size}">\n{body}\n</svg>\n'
    )


def main(font_path):
    seal = glyph_path(font_path, 1024, 0.70)
    inset = 1024 * 0.06
    body = (
        f'  <rect width="1024" height="1024" rx="{1024 * 0.14:.1f}" fill="{VERMILION}"/>\n'
        f'  <rect x="{inset:.1f}" y="{inset:.1f}" width="{1024 - 2 * inset:.1f}" '
        f'height="{1024 - 2 * inset:.1f}" rx="{1024 * 0.14 - inset:.1f}" fill="none" '
        f'stroke="{WASHI}" stroke-width="{1024 * 0.02:.1f}"/>\n'
        f'  <path d="{seal}" fill="{WASHI}"/>'
    )
    (OUT / "hikae-seal.svg").write_text(svg(1024, body), encoding="utf-8")

    tray = glyph_path(font_path, 32, 0.92)
    for theme, color in (("light", "#1F1F1F"), ("dark", "#FFFFFF")):
        (OUT / f"tray-{theme}.svg").write_text(
            svg(32, f'  <path d="{tray}" fill="{color}"/>'), encoding="utf-8"
        )
        paused = (
            f'  <path d="{tray}" fill="{color}" fill-opacity="0.45"/>\n'
            f'  <rect x="20.5" y="19" width="3.5" height="11" rx="0.6" fill="{color}"/>\n'
            f'  <rect x="26" y="19" width="3.5" height="11" rx="0.6" fill="{color}"/>'
        )
        (OUT / f"tray-paused-{theme}.svg").write_text(svg(32, paused), encoding="utf-8")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
