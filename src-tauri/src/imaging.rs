//! Image size limits and bounded decoding (spec section 6.1). Images are untrusted:
//! every decode in the crate goes through this module ([`decode_limited`] for clipboard
//! and stored images, [`decode_small_guessed`] for favicons), and the clipboard reader
//! checks [`rgba_size_ok`] on the header's dimensions before copying any pixel data.

use std::io::Cursor;

use image::{DynamicImage, ImageFormat, ImageReader, Limits, RgbaImage};

/// Decoded-size limit: 256 MiB of RGBA, inclusive. Only an image that would exceed it is
/// rejected (an 8K screenshot is ~133 MB; 8192x8192 is exactly the limit and is allowed).
pub const MAX_DECODED_RGBA_BYTES: usize = 256 * 1024 * 1024;

/// Decoder allocation cap: the RGBA output plus room for the decoder's own buffers.
const MAX_DECODE_ALLOC: u64 = MAX_DECODED_RGBA_BYTES as u64 + 32 * 1024 * 1024;

/// True if a `w`×`h` image fits in [`MAX_DECODED_RGBA_BYTES`] (inclusive) as RGBA. Zero-sized
/// images are rejected. Computed from the dimensions alone, so it can run before any
/// allocation.
pub fn rgba_size_ok(w: u32, h: u32) -> bool {
    w > 0
        && h > 0
        && (w as usize)
            .checked_mul(h as usize)
            .and_then(|n| n.checked_mul(4))
            .is_some_and(|n| n <= MAX_DECODED_RGBA_BYTES)
}

fn limits() -> Limits {
    let mut l = Limits::default();
    l.max_alloc = Some(MAX_DECODE_ALLOC);
    l
}

/// Decodes `bytes` as `format` into RGBA under explicit allocation limits; `None` if the
/// data is malformed, the decoder would exceed the limits, or the result is too large.
pub fn decode_limited(bytes: &[u8], format: ImageFormat) -> Option<RgbaImage> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits());
    let img = reader.decode().ok()?;
    if !rgba_size_ok(img.width(), img.height()) {
        return None;
    }
    Some(img.into_rgba8())
}

/// Decodes a small image of any format the `image` build supports, sniffed from its bytes
/// (favicons: PNG, ICO, BMP). Sides over `max_side` px or decoder allocations over
/// `max_alloc` bytes are refused before decoding; `None` then or if the data is malformed.
pub fn decode_small_guessed(bytes: &[u8], max_side: u32, max_alloc: u64) -> Option<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut l = Limits::default();
    l.max_image_width = Some(max_side);
    l.max_image_height = Some(max_side);
    l.max_alloc = Some(max_alloc);
    reader.limits(l);
    reader.decode().ok()
}

/// [`decode_limited`] for PNG.
pub fn decode_png(bytes: &[u8]) -> Option<RgbaImage> {
    decode_limited(bytes, ImageFormat::Png)
}

/// Width and height from a PNG's IHDR chunk (big-endian at bytes 16..24), without decoding.
pub fn png_dimensions(b: &[u8]) -> Option<(u32, u32)> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if b.get(..8)? != SIGNATURE || b.get(12..16)? != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(b.get(16..20)?.try_into().ok()?);
    let h = u32::from_be_bytes(b.get(20..24)?.try_into().ok()?);
    if w == 0 || h == 0 {
        return None;
    }
    Some((w, h))
}

/// Width and |height| from a packed DIB's BITMAPINFOHEADER (little-endian at 4..12),
/// without decoding. `None` for a short buffer or a non-positive width / zero height.
pub fn dib_dimensions(b: &[u8]) -> Option<(u32, u32)> {
    let header_size = u32::from_le_bytes(b.get(0..4)?.try_into().ok()?);
    if header_size < 40 {
        return None;
    }
    let w = i32::from_le_bytes(b.get(4..8)?.try_into().ok()?);
    let h = i32::from_le_bytes(b.get(8..12)?.try_into().ok()?);
    if w <= 0 || h == 0 {
        return None;
    }
    Some((w as u32, h.unsigned_abs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        RgbaImage::new(w, h).write_to(&mut Cursor::new(&mut out), ImageFormat::Png).unwrap();
        out
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut c = !0u32;
        for &byte in data {
            c ^= u32::from(byte);
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }

    #[test]
    fn size_guard_uses_dimensions_only() {
        assert!(rgba_size_ok(7680, 4320), "8K fits");
        assert!(rgba_size_ok(3840, 2160), "4K fits");
        assert!(rgba_size_ok(8192, 8192), "exactly 256 MiB of RGBA is allowed");
        assert!(!rgba_size_ok(8193, 8192), "one column over 256 MiB is rejected");
        assert!(!rgba_size_ok(20_000, 20_000));
        assert!(!rgba_size_ok(u32::MAX, u32::MAX), "no overflow");
        assert!(!rgba_size_ok(0, 10));
        assert!(!rgba_size_ok(10, 0));
    }

    #[test]
    fn png_header_dimensions() {
        assert_eq!(png_dimensions(&png(37, 5)), Some((37, 5)));
        assert_eq!(png_dimensions(b"\x89PNG\r\n\x1a\n"), None);
        assert_eq!(png_dimensions(b"not a png at all, not at all....."), None);
    }

    #[test]
    fn dib_header_dimensions() {
        let mut d = vec![0u8; 40];
        d[0..4].copy_from_slice(&40u32.to_le_bytes());
        d[4..8].copy_from_slice(&640i32.to_le_bytes());
        d[8..12].copy_from_slice(&(-480i32).to_le_bytes());
        assert_eq!(dib_dimensions(&d), Some((640, 480)));
        d[8..12].copy_from_slice(&i32::MIN.to_le_bytes());
        assert_eq!(dib_dimensions(&d), Some((640, 1 << 31)));
        d[4..8].copy_from_slice(&(-1i32).to_le_bytes());
        assert_eq!(dib_dimensions(&d), None);
        assert_eq!(dib_dimensions(&d[..10]), None);
    }

    #[test]
    fn png_whose_header_claims_huge_size_is_rejected() {
        // A real 1x1 PNG with the IHDR patched to 100000x100000 (CRC fixed up): the
        // limits must stop the decoder before it allocates 40 GB.
        let mut b = png(1, 1);
        b[16..20].copy_from_slice(&100_000u32.to_be_bytes());
        b[20..24].copy_from_slice(&100_000u32.to_be_bytes());
        let crc = crc32(&b[12..29]);
        b[29..33].copy_from_slice(&crc.to_be_bytes());
        assert_eq!(png_dimensions(&b), Some((100_000, 100_000)));
        assert!(decode_png(&b).is_none());
    }

    #[test]
    fn png_zero_size_is_none() {
        let mut b = png(1, 1);
        b[16..20].copy_from_slice(&0u32.to_be_bytes());
        let crc = crc32(&b[12..29]);
        b[29..33].copy_from_slice(&crc.to_be_bytes());
        assert_eq!(png_dimensions(&b), None);
    }

    #[test]
    fn decodes_normal_png() {
        assert_eq!(decode_png(&png(3, 2)).unwrap().dimensions(), (3, 2));
    }

    #[test]
    fn small_guessed_decode_sniffs_the_format_and_caps_the_sides() {
        let img = decode_small_guessed(&png(16, 8), 64, 1 << 20).unwrap();
        assert_eq!((img.width(), img.height()), (16, 8));
        assert!(decode_small_guessed(&png(65, 1), 64, 1 << 20).is_none(), "side over the cap");
        assert!(decode_small_guessed(b"not an image", 64, 1 << 20).is_none());
    }
}
