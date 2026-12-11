//! Renders text as a QR code (an SVG string) for the preview.

use qrcode::render::svg;
use qrcode::{EcLevel, QrCode};

/// The error `svg_for` returns when the text does not fit in any QR code.
pub const TOO_LONG: &str = "too long";

/// An SVG of `text` as a QR code: error correction M, quiet zone 4, one unit per module (so the
/// `viewBox` side equals the module count), dark `#000` on light `#fff`.
pub fn svg_for(text: &str) -> Result<String, &'static str> {
    let code = QrCode::with_error_correction_level(text, EcLevel::M).map_err(|_| TOO_LONG)?;
    Ok(code
        .render::<svg::Color>()
        .quiet_zone(true)
        .module_dimensions(1, 1)
        .dark_color(svg::Color("#000"))
        .light_color(svg::Color("#fff"))
        .build())
}

#[cfg(test)]
mod tests {
    use super::{TOO_LONG, svg_for};

    #[test]
    fn short_text_is_version_one_with_quiet_zone() {
        let svg = svg_for("hello").unwrap();
        assert!(svg.contains(r#"viewBox="0 0 29 29""#), "{svg}");
    }

    #[test]
    fn level_m_is_used() {
        // Level L would fit these 15 bytes in version 1; level M needs version 2.
        let svg = svg_for("abcdefghijklmno").unwrap();
        assert!(svg.contains(r#"viewBox="0 0 33 33""#), "{svg}");
    }

    #[test]
    fn too_long_is_reported() {
        assert_eq!(svg_for(&"a".repeat(2400)), Err(TOO_LONG));
        assert!(svg_for(&"a".repeat(2000)).is_ok());
    }
}
