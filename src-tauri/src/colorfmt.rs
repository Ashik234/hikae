//! Colour text conversion (HEX / RGB / HSL) for the "Paste as…" transforms. Accepts the
//! same shapes as `detect::is_color`. Neither input nor output is logged.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: f64,
}

fn byte(v: f64) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

fn num(p: &str) -> Option<f64> {
    p.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// A channel: a plain number 0-255 or a percentage scaled x2.55.
fn channel(p: &str) -> Option<u8> {
    Some(match p.strip_suffix('%') {
        Some(n) => byte(num(n)? * 255.0 / 100.0), // x2.55 without the float error (50% is exactly 127.5)
        None => byte(num(p)?),
    })
}

/// Alpha: 0-1 or a percentage.
fn alpha(p: &str) -> Option<f64> {
    let v = match p.strip_suffix('%') {
        Some(n) => num(n)? / 100.0,
        None => num(p)?,
    };
    Some(v.clamp(0.0, 1.0) + 0.0) // + 0.0 turns -0.0 into 0.0
}

/// Saturation / lightness as a 0-1 fraction (the `%` is optional).
fn pct(p: &str) -> Option<f64> {
    Some((num(p.strip_suffix('%').unwrap_or(p))? / 100.0).clamp(0.0, 1.0))
}

pub fn parse_color(s: &str) -> Option<Rgba> {
    let t = s.trim();
    if let Some(hex) = t.strip_prefix('#') {
        if !matches!(hex.len(), 3 | 4 | 6 | 8) || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let d: Vec<u32> = hex.chars().filter_map(|c| c.to_digit(16)).collect();
        let (r, g, b, a) = if d.len() <= 4 {
            let e = |i: usize| d.get(i).map_or(255, |v| v * 17);
            (e(0), e(1), e(2), e(3))
        } else {
            let e = |i: usize| d.get(i * 2).map_or(255, |v| v * 16 + d[i * 2 + 1]);
            (e(0), e(1), e(2), e(3))
        };
        return Some(Rgba { r: r as u8, g: g as u8, b: b as u8, a: f64::from(a as u8) / 255.0 });
    }
    // Same shape as `detect::is_color` (shared splitter). Deliberately narrower: `deg` is
    // only valid on an hsl hue and `%` only on rgb channels / alpha / hsl s and l, and
    // non-finite numbers (`inf`, `nan`) are rejected; those give None (text left unchanged)
    // even though `is_color` still classes them as colours.
    let (is_rgb, parts) = crate::detect::color_func_parts(t)?;
    let a = match parts.get(3) {
        Some(p) => alpha(p)?,
        None => 1.0,
    };
    if is_rgb {
        return Some(Rgba { r: channel(&parts[0])?, g: channel(&parts[1])?, b: channel(&parts[2])?, a });
    }
    let h = num(parts[0].strip_suffix("deg").unwrap_or(&parts[0]))?.rem_euclid(360.0);
    let (s, l) = (pct(&parts[1])?, pct(&parts[2])?);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Some(Rgba { r: byte((r + m) * 255.0), g: byte((g + m) * 255.0), b: byte((b + m) * 255.0), a })
}

/// Alpha rounded to 2 decimals (half away from zero); one rule shared by every output.
fn alpha2(a: f64) -> f64 {
    (a * 100.0).round() / 100.0
}

/// Alpha text with trailing zeros dropped; `None` when it rounds to fully opaque.
fn alpha_text(a: f64) -> Option<String> {
    let a = alpha2(a);
    if a >= 1.0 {
        return None;
    }
    Some(format!("{a:.2}").trim_end_matches('0').trim_end_matches('.').to_string())
}

pub fn to_hex(c: Rgba) -> String {
    if alpha2(c.a) >= 1.0 {
        format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b)
    } else {
        format!("#{:02X}{:02X}{:02X}{:02X}", c.r, c.g, c.b, byte(c.a * 255.0))
    }
}

pub fn to_rgb(c: Rgba) -> String {
    match alpha_text(c.a) {
        None => format!("rgb({}, {}, {})", c.r, c.g, c.b),
        Some(a) => format!("rgba({}, {}, {}, {a})", c.r, c.g, c.b),
    }
}

pub fn to_hsl(c: Rgba) -> String {
    let (r, g, b) = (f64::from(c.r) / 255.0, f64::from(c.g) / 255.0, f64::from(c.b) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let l = (max + min) / 2.0;
    let (h, s) = if d == 0.0 {
        (0.0, 0.0)
    } else {
        let s = d / (1.0 - (2.0 * l - 1.0).abs());
        let h = if max == r {
            ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        (h * 60.0, s)
    };
    let h = (h.round() as i64).rem_euclid(360);
    let (s, l) = ((s * 100.0).round() as i64, (l * 100.0).round() as i64);
    match alpha_text(c.a) {
        None => format!("hsl({h}, {s}%, {l}%)"),
        Some(a) => format!("hsla({h}, {s}%, {l}%, {a})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversion_table() {
        let rows = [
            ("#5B5BD6", "#5B5BD6", "rgb(91, 91, 214)", "hsl(240, 60%, 60%)"),
            ("#fff", "#FFFFFF", "rgb(255, 255, 255)", "hsl(0, 0%, 100%)"),
            ("#5B5BD6FF", "#5B5BD6", "rgb(91, 91, 214)", "hsl(240, 60%, 60%)"),
            ("rgba(255, 0, 0, 0.5)", "#FF000080", "rgba(255, 0, 0, 0.5)", "hsla(0, 100%, 50%, 0.5)"),
            ("hsl(120deg 100% 25%)", "#008000", "rgb(0, 128, 0)", "hsl(120, 100%, 25%)"),
            ("rgb(300, -5, 0)", "#FF0000", "rgb(255, 0, 0)", "hsl(0, 100%, 50%)"),
            ("rgb(50% 0% 100% / 25%)", "#8000FF40", "rgba(128, 0, 255, 0.25)", "hsla(270, 100%, 50%, 0.25)"),
            ("#0000", "#00000000", "rgba(0, 0, 0, 0)", "hsla(0, 0%, 0%, 0)"),
        ];
        for (input, hex, rgb, hsl) in rows {
            let c = parse_color(input).unwrap_or_else(|| panic!("parse {input}"));
            assert_eq!(to_hex(c), hex, "hex {input}");
            assert_eq!(to_rgb(c), rgb, "rgb {input}");
            assert_eq!(to_hsl(c), hsl, "hsl {input}");
        }
    }

    #[test]
    fn alpha_rounding_and_edges() {
        let rgba = |s: &str| to_rgb(parse_color(s).unwrap());
        assert_eq!(rgba("rgba(1, 2, 3, 0.125)"), "rgba(1, 2, 3, 0.13)");
        assert_eq!(rgba("rgba(1, 2, 3, 0.625)"), "rgba(1, 2, 3, 0.63)");
        let z = parse_color("rgba(1, 2, 3, -0)").unwrap();
        assert_eq!(to_rgb(z), "rgba(1, 2, 3, 0)");
        assert_eq!(to_hex(z), "#01020300");
        let z = parse_color("rgba(1, 2, 3, -0%)").unwrap();
        assert_eq!(to_rgb(z), "rgba(1, 2, 3, 0)");
        // 0.996 rounds to opaque in every output.
        let o = parse_color("rgba(1, 2, 3, 0.996)").unwrap();
        assert_eq!(to_hex(o), "#010203");
        assert_eq!(to_rgb(o), "rgb(1, 2, 3)");
        assert_eq!(to_hsl(o), "hsl(210, 50%, 1%)");
    }

    #[test]
    fn hue_wraps_and_hex_alpha_reads_back() {
        assert_eq!(to_hex(parse_color("hsl(360, 100%, 50%)").unwrap()), "#FF0000");
        assert_eq!(to_hex(parse_color("hsl(-120, 100%, 50%)").unwrap()), "#0000FF");
        assert_eq!(to_rgb(parse_color("#FF000080").unwrap()), "rgba(255, 0, 0, 0.5)");
    }

    #[test]
    fn rejects_non_colours() {
        assert_eq!(parse_color("red"), None);
        assert_eq!(parse_color("#12345"), None);
        assert_eq!(parse_color("rgb(1, 2)"), None);
    }
}
