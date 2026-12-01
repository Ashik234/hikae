//! Reading the clipboard: text, image (PNG / DIBV5 / DIB), privacy flags, source app.

use windows::Win32::System::DataExchange::{GetClipboardOwner, GetClipboardSequenceNumber};

use super::formats::{CF_DIB, CF_DIBV5, CF_UNICODETEXT, global_bytes, read_flags, registered};
use super::{ClipError, OpenGuard, lock_clipboard, owner};
use crate::privacy::PrivacyFlags;

/// One clipboard snapshot. Deliberately not `Debug`, so its content cannot end up in logs.
#[derive(Clone)]
pub struct RawClip {
    pub text: Option<String>,
    pub image: Option<image::RgbaImage>,
    pub flags: PrivacyFlags,
    pub source_exe: Option<String>,
    pub sequence: u32,
}

enum RawImage {
    Png(Vec<u8>),
    Dib(Vec<u8>),
}

/// Snapshot of the clipboard. Holds the clipboard only while copying bytes out;
/// decoding and the owner process lookup happen after it is closed.
pub fn read_clipboard() -> Result<RawClip, ClipError> {
    let lock = lock_clipboard();
    let open = OpenGuard::open(&lock)?;
    // SAFETY: plain Win32 queries while the clipboard is open.
    let sequence = unsafe { GetClipboardSequenceNumber() };
    let owner_hwnd = unsafe { GetClipboardOwner() }.ok();
    let flags = read_flags();
    let text = global_bytes(CF_UNICODETEXT);
    let image = global_bytes(registered().png)
        .map(RawImage::Png)
        .or_else(|| global_bytes(CF_DIBV5).map(RawImage::Dib))
        .or_else(|| global_bytes(CF_DIB).map(RawImage::Dib));
    drop(open);
    drop(lock);

    Ok(RawClip {
        text: text.map(|b| utf16z_to_string(&b)),
        image: image.and_then(|img| match img {
            RawImage::Png(b) => decode_png(&b),
            RawImage::Dib(b) => decode_dib(&b),
        }),
        flags,
        source_exe: owner::exe_from_owner(owner_hwnd),
        sequence,
    })
}

/// UTF-16LE bytes up to the first NUL (or the end).
fn utf16z_to_string(b: &[u8]) -> String {
    let units: Vec<u16> = b
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .take_while(|&u| u != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

fn decode_png(b: &[u8]) -> Option<image::RgbaImage> {
    image::load_from_memory_with_format(b, image::ImageFormat::Png)
        .ok()
        .map(|i| i.to_rgba8())
}

const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;

fn u32_at(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(off..off + 4)?.try_into().ok()?))
}

/// Decodes a packed DIB (BITMAPINFOHEADER/V4/V5 + optional masks/palette + pixels) by
/// prepending a BITMAPFILEHEADER and decoding it as BMP. For 32-bit uncompressed DIBs the
/// fourth byte is used as alpha, unless every alpha byte is 0 (then the image is opaque).
pub(super) fn decode_dib(dib: &[u8]) -> Option<image::RgbaImage> {
    let header_size = u32_at(dib, 0)? as usize;
    if header_size < 40 || dib.len() < header_size {
        return None;
    }
    let width = u32_at(dib, 4)? as i32;
    let height = u32_at(dib, 8)? as i32;
    let bit_count = u16::from_le_bytes([dib[14], dib[15]]);
    let compression = u32_at(dib, 16)?;
    let clr_used = u32_at(dib, 32)? as usize;

    let palette = match clr_used {
        0 if bit_count <= 8 => (1usize << bit_count) * 4,
        n => n * 4,
    };
    let stride = (width.unsigned_abs() as usize * bit_count as usize).div_ceil(32) * 4;
    let pixels_len = stride * height.unsigned_abs() as usize;
    let mut offset = header_size + palette;
    if compression == BI_BITFIELDS {
        // BITMAPINFOHEADER is followed by three DWORD masks. V4/V5 headers hold the masks
        // themselves, but some producers still append them; detect that by the data size.
        if header_size == 40 || dib.len() >= offset + 12 + pixels_len {
            offset += 12;
        }
    }

    let mut bmp = Vec::with_capacity(14 + dib.len());
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&((14 + dib.len()) as u32).to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&((14 + offset) as u32).to_le_bytes());
    bmp.extend_from_slice(dib);
    let mut img = image::load_from_memory_with_format(&bmp, image::ImageFormat::Bmp)
        .ok()?
        .to_rgba8();

    let alpha_in_byte3 = compression == BI_RGB
        || (compression == BI_BITFIELDS && header_size >= 108 && u32_at(dib, 52)? == 0xFF00_0000);
    if bit_count == 32 && alpha_in_byte3 {
        let data = dib.get(offset..offset + pixels_len)?;
        let all_zero = data.as_chunks::<4>().0.iter().all(|px| px[3] == 0);
        let (w, h) = img.dimensions();
        for y in 0..h {
            let src_row = (if height > 0 { h - 1 - y } else { y }) as usize;
            for x in 0..w {
                let a = if all_zero {
                    255
                } else {
                    data[src_row * stride + x as usize * 4 + 3]
                };
                img.get_pixel_mut(x, y).0[3] = a;
            }
        }
    }
    Some(img)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 32-bit BI_RGB DIB, 2x2, rows given top to bottom as BGRA.
    fn dib32(rows_top_down: [[[u8; 4]; 2]; 2], top_down: bool) -> Vec<u8> {
        let mut d = Vec::new();
        d.extend_from_slice(&40u32.to_le_bytes());
        d.extend_from_slice(&2i32.to_le_bytes());
        d.extend_from_slice(&(if top_down { -2i32 } else { 2 }).to_le_bytes());
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&32u16.to_le_bytes());
        d.extend_from_slice(&[0; 24]); // compression .. clr_important
        let order: Vec<usize> = if top_down { vec![0, 1] } else { vec![1, 0] };
        for r in order {
            for px in rows_top_down[r] {
                d.extend_from_slice(&px);
            }
        }
        d
    }

    const RED: [u8; 4] = [0, 0, 255, 0];
    const BLUE: [u8; 4] = [255, 0, 0, 0];

    #[test]
    fn bottom_up_dib_rows_are_flipped() {
        let img = decode_dib(&dib32([[RED, RED], [BLUE, BLUE]], false)).unwrap();
        assert_eq!(img.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(img.get_pixel(0, 1).0, [0, 0, 255, 255]);
    }

    #[test]
    fn top_down_dib_keeps_row_order() {
        let img = decode_dib(&dib32([[RED, RED], [BLUE, BLUE]], true)).unwrap();
        assert_eq!(img.get_pixel(1, 0).0, [255, 0, 0, 255]);
        assert_eq!(img.get_pixel(1, 1).0, [0, 0, 255, 255]);
    }

    #[test]
    fn non_zero_alpha_is_respected() {
        let half = [0, 0, 255, 128];
        let img = decode_dib(&dib32([[half, RED], [BLUE, BLUE]], false)).unwrap();
        assert_eq!(img.get_pixel(0, 0).0, [255, 0, 0, 128]);
        assert_eq!(img.get_pixel(1, 0).0[3], 0);
    }

    #[test]
    fn utf16_stops_at_nul() {
        let b: Vec<u8> = "hi\0junk"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(utf16z_to_string(&b), "hi");
    }
}
