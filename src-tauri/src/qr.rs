//! Renders text as a QR code (an SVG string) for the preview, and reads the QR codes in a
//! copied image (the OCR worker stores them for search and the QR line).
//!
//! Never logs what a code holds.

use image::RgbaImage;
use qrcode::render::svg;
use qrcode::{EcLevel, QrCode};

/// Images are shrunk to this long side before scanning; smaller ones are scanned as they are.
pub const SCAN_MAX_SIDE: u32 = 2560;
/// At most this many codes are kept per image.
pub const MAX_CODES: usize = 4;
/// Each code is cut to this many characters.
pub const MAX_CODE_CHARS: usize = 4096;
/// The smallest QR code (version 1) is 21 modules wide: a thinner image cannot hold one.
const MIN_SIDE: u32 = 21;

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

/// The texts of the QR codes in `img`, at most [`MAX_CODES`], each at most [`MAX_CODE_CHARS`]
/// characters. Runs on the caller's thread (the OCR worker), never under the store lock.
///
/// The decoder (rqrr) has assertions that crafted input can reach, and release builds abort on
/// panic: the OCR worker marks the image as scanned before calling this (`begin_qr_scan`), so a
/// crash is never repeated. Images too small to hold a code are not handed to it at all.
pub fn scan(img: &RgbaImage) -> Vec<String> {
    let img = crate::ocr::downscale_to_fit(img, SCAN_MAX_SIDE);
    let (w, h) = img.dimensions();
    if w.min(h) < MIN_SIDE {
        return Vec::new();
    }
    let mut prepared =
        rqrr::PreparedImage::prepare_from_greyscale(w as usize, h as usize, |x, y| grey(img.get_pixel(x as u32, y as u32).0));
    let codes = prepared
        .detect_grids()
        .into_iter()
        .filter_map(|grid| grid.decode().ok().map(|(_, text)| text))
        .filter(|text| !text.is_empty())
        .take(MAX_CODES)
        .collect();
    cap_codes(codes)
}

/// The luminance of an RGBA pixel laid over white (a transparent screenshot area reads as
/// light, as it shows in most viewers).
fn grey([r, g, b, a]: [u8; 4]) -> u8 {
    let luma = (299 * r as u32 + 587 * g as u32 + 114 * b as u32) / 1000;
    ((luma * a as u32 + 255 * (255 - a as u32)) / 255) as u8
}

/// Drops empty codes, keeps the first [`MAX_CODES`] and cuts each to [`MAX_CODE_CHARS`]
/// characters (on a char boundary).
pub fn cap_codes(codes: Vec<String>) -> Vec<String> {
    codes
        .into_iter()
        .filter(|c| !c.is_empty())
        .take(MAX_CODES)
        .map(|c| match c.char_indices().nth(MAX_CODE_CHARS) {
            Some((cut, _)) => c[..cut].to_string(),
            None => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` as a QR code, 4 px per module with a 4-module quiet zone, black on white.
    fn draw(text: &str) -> RgbaImage {
        let code = QrCode::new(text).unwrap();
        let n = code.width() as u32;
        let colors = code.to_colors();
        let (px, quiet) = (4, 4);
        let side = (n + 2 * quiet) * px;
        RgbaImage::from_fn(side, side, |x, y| {
            let (mx, my) = (x / px, y / px);
            let dark = mx >= quiet
                && my >= quiet
                && mx < n + quiet
                && my < n + quiet
                && colors[((my - quiet) * n + (mx - quiet)) as usize] == qrcode::Color::Dark;
            if dark { image::Rgba([0, 0, 0, 255]) } else { image::Rgba([255, 255, 255, 255]) }
        })
    }

    #[test]
    fn scan_reads_one_code() {
        assert_eq!(scan(&draw("https://example.com/qr?x=1")), vec!["https://example.com/qr?x=1".to_string()]);
    }

    #[test]
    fn scan_finds_a_small_code_in_a_big_screenshot() {
        let mut canvas = RgbaImage::from_pixel(3200, 1800, image::Rgba([255, 255, 255, 255]));
        image::imageops::overlay(&mut canvas, &draw("https://example.com/qr?x=1"), 2000, 1000);
        assert_eq!(scan(&canvas), vec!["https://example.com/qr?x=1".to_string()]);
    }

    #[test]
    fn scan_of_a_plain_image_is_empty() {
        let plain = RgbaImage::from_pixel(640, 480, image::Rgba([200, 120, 40, 255]));
        assert!(scan(&plain).is_empty());
    }

    #[test]
    fn scan_skips_images_too_small_for_a_code() {
        for (w, h) in [(0, 0), (1, 1), (20, 400), (400, 20)] {
            assert!(scan(&RgbaImage::new(w, h)).is_empty(), "{w}x{h}");
        }
    }

    #[test]
    fn cap_codes_keeps_the_first_four() {
        let codes: Vec<String> = (1..=5).map(|i| format!("code {i}")).collect();
        assert_eq!(cap_codes(codes), vec!["code 1", "code 2", "code 3", "code 4"]);
    }

    #[test]
    fn cap_codes_cuts_long_codes_on_a_char_boundary() {
        // 2-byte characters: a byte cut at 4096 would land inside one.
        let long = "é".repeat(5000);
        let out = cap_codes(vec![long]);
        assert_eq!(out[0].chars().count(), MAX_CODE_CHARS);
        assert!(out[0].chars().all(|c| c == 'é'));
    }

    #[test]
    fn cap_codes_drops_empty_codes() {
        assert_eq!(cap_codes(vec![String::new(), "a".into(), String::new()]), vec!["a"]);
    }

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
