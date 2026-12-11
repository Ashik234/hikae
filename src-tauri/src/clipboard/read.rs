//! Reading the clipboard: text, image (PNG / DIBV5 / DIB), a file list, privacy flags,
//! source app.

use std::convert::Infallible;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use windows::Win32::System::DataExchange::{GetClipboardOwner, GetClipboardSequenceNumber};

use super::formats::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT, read_flags, registered, with_global};
use super::{ClipError, OpenGuard, lock_clipboard, owner};
use crate::imaging::{self, MAX_DECODED_RGBA_BYTES};
use crate::privacy::{self, Decision, PrivacyFlags};

/// One clipboard snapshot. Deliberately not `Debug`, so its content cannot end up in logs.
#[derive(Clone)]
pub struct RawClip {
    pub text: Option<String>,
    pub image: Option<image::RgbaImage>,
    /// The copied files (CF_HDROP), in order. The capture uses them only when there is no
    /// text and no image.
    pub files: Option<Vec<PathBuf>>,
    pub flags: PrivacyFlags,
    pub source_exe: Option<String>,
    pub sequence: u32,
}

/// What is known about the clipboard before any content is copied.
pub struct ClipHeader<'a> {
    pub sequence: u32,
    pub flags: &'a PrivacyFlags,
    /// Lowercase executable name of the owner (or foreground) process.
    pub source_exe: Option<&'a str>,
}

/// Result of [`read_clipboard_gated`].
pub enum ReadOutcome<T> {
    Read(RawClip),
    /// The gate refused; no text or image bytes were copied.
    Declined(T),
}

enum RawImage {
    Png(Vec<u8>),
    Dib(Vec<u8>),
}

/// An image format's block, judged from its header before anything is copied.
enum ImageBlock {
    Copied(Vec<u8>),
    /// Decoded RGBA would exceed [`MAX_DECODED_RGBA_BYTES`]. Every format holds the same
    /// image, so the others are not tried.
    TooLarge,
    /// Header unreadable: the next format is tried.
    Unreadable,
}

/// Snapshot of the clipboard with no gate: all content is copied. The capture path uses
/// [`read_clipboard_gated`].
pub fn read_clipboard() -> Result<RawClip, ClipError> {
    match read_clipboard_gated(|_| Ok::<(), Infallible>(()))? {
        ReadOutcome::Read(clip) => Ok(clip),
        ReadOutcome::Declined(never) => match never {},
    }
}

/// Opens the clipboard, reads its sequence number, privacy flags and source app, and asks
/// `gate` whether to go on, all before copying any content: paused, private or ignored
/// content never enters this process. An image whose header announces more than
/// [`MAX_DECODED_RGBA_BYTES`] of RGBA is not copied either. The clipboard is held only
/// while copying; decoding happens after it is closed.
pub fn read_clipboard_gated<T>(
    gate: impl FnOnce(&ClipHeader) -> Result<(), T>,
) -> Result<ReadOutcome<T>, ClipError> {
    let lock = lock_clipboard();
    let open = OpenGuard::open(&lock)?;
    // SAFETY: plain Win32 queries while the clipboard is open.
    let sequence = unsafe { GetClipboardSequenceNumber() };
    let owner_hwnd = unsafe { GetClipboardOwner() }.ok();
    let flags = read_flags();
    let source_exe = owner::exe_from_owner(owner_hwnd);
    let header = ClipHeader { sequence, flags: &flags, source_exe: source_exe.as_deref() };
    if let Err(declined) = gate(&header) {
        return Ok(ReadOutcome::Declined(declined));
    }
    let text = with_global(CF_UNICODETEXT, utf16z_to_string);
    let image = read_image_block();
    let files = with_global(CF_HDROP, parse_drop_files).flatten();
    drop(open);
    drop(lock);

    Ok(ReadOutcome::Read(RawClip {
        text,
        image: image.and_then(|img| match img {
            RawImage::Png(b) => imaging::decode_png(&b),
            RawImage::Dib(b) => decode_dib(&b),
        }),
        files,
        flags,
        source_exe,
        sequence,
    }))
}

/// The clipboard's text (CF_UNICODETEXT), for a snippet's `{clipboard}`, read through the
/// same privacy flags as capture: `None` when there is no text or the content is flagged
/// private (then no text is copied). Never copies an image or a file list.
pub fn read_text_unless_private() -> Result<Option<String>, ClipError> {
    let lock = lock_clipboard();
    let _open = OpenGuard::open(&lock)?;
    if privacy::decide(&read_flags(), None, &[], false) != Decision::Record {
        return Ok(None);
    }
    Ok(with_global(CF_UNICODETEXT, utf16z_to_string))
}

/// Copies the first image format with a readable header (PNG, then DIBV5, then DIB) if
/// its dimensions pass the size guard. Call while the clipboard is open.
fn read_image_block() -> Option<RawImage> {
    type Dims = fn(&[u8]) -> Option<(u32, u32)>;
    type Wrap = fn(Vec<u8>) -> RawImage;
    let formats: [(u32, Dims, Wrap); 3] = [
        (registered().png, imaging::png_dimensions, RawImage::Png),
        (CF_DIBV5, imaging::dib_dimensions, RawImage::Dib),
        (CF_DIB, imaging::dib_dimensions, RawImage::Dib),
    ];
    for (fmt, dims, wrap) in formats {
        match with_global(fmt, |b| check_block(b, dims(b))) {
            None | Some(ImageBlock::Unreadable) => continue,
            Some(ImageBlock::TooLarge) => return None,
            Some(ImageBlock::Copied(bytes)) => return Some(wrap(bytes)),
        }
    }
    None
}

/// Slack for headers, masks and a palette on top of the RGBA size, for the block itself.
const BLOCK_SLACK: usize = 64 * 1024;

fn check_block(b: &[u8], dims: Option<(u32, u32)>) -> ImageBlock {
    match dims {
        None => ImageBlock::Unreadable,
        Some((w, h)) if !imaging::rgba_size_ok(w, h) || b.len() > MAX_DECODED_RGBA_BYTES + BLOCK_SLACK => {
            ImageBlock::TooLarge
        }
        Some(_) => ImageBlock::Copied(b.to_vec()),
    }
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

/// The paths of a DROPFILES block (CF_HDROP), in order. The block is untrusted: `None` when
/// the header is shorter than its 20 bytes or `pFiles` points outside the block. Names are
/// UTF-16 when `fWide` is set, else ANSI (the system code page). A last name without its NUL
/// is dropped, and the list ends at an empty name or the end of the block.
pub(super) fn parse_drop_files(b: &[u8]) -> Option<Vec<PathBuf>> {
    const HEADER: usize = 20;
    let p_files = usize::try_from(u32_at(b, 0)?).ok()?;
    let wide = u32_at(b, 16)? != 0;
    if p_files < HEADER {
        return None;
    }
    let list = b.get(p_files..)?;
    let mut paths = Vec::new();
    if wide {
        let units: Vec<u16> = list.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect();
        let mut names = units.split(|&u| u == 0);
        names.next_back(); // after the last NUL: empty, or an unterminated name
        for name in names {
            if name.is_empty() {
                break;
            }
            paths.push(PathBuf::from(OsString::from_wide(name)));
        }
    } else {
        let mut names = list.split(|&c| c == 0);
        names.next_back(); // after the last NUL: empty, or an unterminated name
        for name in names {
            if name.is_empty() {
                break;
            }
            if let Some(units) = ansi_to_wide(name) {
                paths.push(PathBuf::from(OsString::from_wide(&units)));
            }
        }
    }
    Some(paths)
}

/// `s` (the system ANSI code page) as UTF-16; `None` if it cannot be converted.
fn ansi_to_wide(s: &[u8]) -> Option<Vec<u16>> {
    use windows::Win32::Globalization::{CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
    // The binding converts the length to i32 and panics above that.
    if s.is_empty() || i32::try_from(s.len()).is_err() {
        return None;
    }
    // SAFETY: `s` is a valid slice; the first call only measures.
    let len = unsafe { MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), s, None) };
    let mut out = vec![0u16; usize::try_from(len).ok().filter(|&n| n > 0)?];
    // SAFETY: `out` holds the measured length.
    let written = unsafe { MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), s, Some(&mut out)) };
    out.truncate(usize::try_from(written).ok().filter(|&n| n > 0)?);
    Some(out)
}

const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;
const VALID_BIT_COUNTS: [u16; 6] = [1, 4, 8, 16, 24, 32];

fn u32_at(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(off..off.checked_add(4)?)?.try_into().ok()?))
}

/// Decodes a packed DIB (BITMAPINFOHEADER/V4/V5 + optional masks/palette + pixels) by
/// prepending a BITMAPFILEHEADER and decoding it as BMP. For 32-bit uncompressed DIBs the
/// fourth byte is used as alpha, unless every alpha byte is 0 (then the image is opaque).
/// The data is untrusted: every size is computed with checked arithmetic, and malformed,
/// truncated or oversized ([`imaging::rgba_size_ok`]) bitmaps are rejected.
pub(super) fn decode_dib(dib: &[u8]) -> Option<image::RgbaImage> {
    let header_size = usize::try_from(u32_at(dib, 0)?).ok()?;
    if header_size < 40 || dib.len() < header_size {
        return None;
    }
    let (width, height_abs) = imaging::dib_dimensions(dib)?;
    if !imaging::rgba_size_ok(width, height_abs) {
        return None;
    }
    let bottom_up = u32_at(dib, 8)? as i32 > 0;
    let bit_count = u16::from_le_bytes(dib.get(14..16)?.try_into().ok()?);
    if !VALID_BIT_COUNTS.contains(&bit_count) {
        return None;
    }
    let compression = u32_at(dib, 16)?;
    let clr_used = usize::try_from(u32_at(dib, 32)?).ok()?;

    let palette = match clr_used {
        0 if bit_count <= 8 => (1usize << bit_count) * 4,
        n => n.checked_mul(4)?,
    };
    let stride = (width as usize)
        .checked_mul(usize::from(bit_count))?
        .div_ceil(32)
        .checked_mul(4)?;
    let pixels_len = stride.checked_mul(height_abs as usize)?;
    let mut offset = header_size.checked_add(palette)?;
    if compression == BI_BITFIELDS {
        // BITMAPINFOHEADER is followed by three DWORD masks. V4/V5 headers hold the masks
        // themselves, but some producers still append them; detect that by the data size.
        let with_masks = offset.checked_add(12)?;
        if header_size == 40 || with_masks.checked_add(pixels_len).is_some_and(|end| dib.len() >= end) {
            offset = with_masks;
        }
    }
    let uncompressed = compression == BI_RGB || compression == BI_BITFIELDS;
    if uncompressed && offset.checked_add(pixels_len).is_none_or(|end| dib.len() < end) {
        return None; // truncated
    }

    let file_size = u32::try_from(dib.len().checked_add(14)?).ok()?;
    let data_offset = u32::try_from(offset.checked_add(14)?).ok()?;
    let mut bmp = Vec::with_capacity(14 + dib.len());
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&file_size.to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&data_offset.to_le_bytes());
    bmp.extend_from_slice(dib);
    let mut img = imaging::decode_limited(&bmp, image::ImageFormat::Bmp)?;
    if img.dimensions() != (width, height_abs) {
        return None;
    }

    let alpha_in_byte3 = compression == BI_RGB
        || (compression == BI_BITFIELDS && header_size >= 108 && u32_at(dib, 52)? == 0xFF00_0000);
    if bit_count == 32 && alpha_in_byte3 {
        let data = dib.get(offset..offset.checked_add(pixels_len)?)?;
        let all_zero = data.as_chunks::<4>().0.iter().all(|px| px[3] == 0);
        let (w, h) = img.dimensions();
        for y in 0..h {
            let src_row = (if bottom_up { h - 1 - y } else { y }) as usize;
            let row = data.get(src_row * stride..)?;
            for x in 0..w {
                let a = if all_zero { 255 } else { *row.get(x as usize * 4 + 3)? };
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

    /// BITMAPINFOHEADER with the given fields, followed by `pixel_bytes` zero bytes.
    fn header(width: i32, height: i32, bit_count: u16, compression: u32, clr_used: u32, pixel_bytes: usize) -> Vec<u8> {
        let mut d = Vec::new();
        d.extend_from_slice(&40u32.to_le_bytes());
        d.extend_from_slice(&width.to_le_bytes());
        d.extend_from_slice(&height.to_le_bytes());
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&bit_count.to_le_bytes());
        d.extend_from_slice(&compression.to_le_bytes());
        d.extend_from_slice(&[0; 12]); // size image, resolution
        d.extend_from_slice(&clr_used.to_le_bytes());
        d.extend_from_slice(&[0; 4]); // clr_important
        d.resize(d.len() + pixel_bytes, 0);
        d
    }

    #[test]
    fn hostile_dib_headers_are_rejected_without_panicking() {
        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("huge dims", header(i32::MAX, i32::MAX, 32, 0, 0, 64)),
            ("min width", header(i32::MIN, 1, 32, 0, 0, 64)),
            ("min height", header(1, i32::MIN, 32, 0, 0, 64)),
            ("min width and height", header(i32::MIN, i32::MIN, 32, 0, 0, 64)),
            ("100 000 square", header(100_000, 100_000, 32, 0, 0, 64)),
            ("100 000 wide, 1 row", header(100_000, 1, 32, 0, 0, 64)),
            ("100 000 high, 1 column", header(1, 100_000, 32, 0, 0, 64)),
            ("100 000 high, top-down", header(1, -100_000, 32, 0, 0, 64)),
            ("zero width and height", header(0, 0, 32, 0, 0, 16)),
            // 4x4 at 24 bpp is 48 bytes (stride 12); the header claims 32 bpp (64 bytes).
            ("bit count 32, 24-bit buffer", header(4, 4, 32, 0, 0, 48)),
            ("clr_used overflow, 8 bpp", header(2, 2, 8, 0, u32::MAX, 16)),
            ("clr_used overflow, 32 bpp", header(2, 2, 32, 0, 0x4000_0000, 16)),
            ("clr_used overflow, bitfields", header(2, 2, 32, 3, u32::MAX, 28)),
            ("huge width, 1 row", header(i32::MAX, 1, 32, 0, 0, 64)),
            ("negative width", header(-2, 2, 32, 0, 0, 16)),
            ("zero width", header(0, 2, 32, 0, 0, 16)),
            ("zero height", header(2, 0, 32, 0, 0, 16)),
            ("bit count 0", header(2, 2, 0, 0, 0, 16)),
            ("bit count 33", header(2, 2, 33, 0, 0, 16)),
            ("bit count 64", header(2, 2, 64, 0, 0, 64)),
            ("huge dims, 64 bpp", header(i32::MAX, i32::MAX, 64, 0, 0, 64)),
            ("huge dims, bit count 0xffff, bitfields", header(i32::MAX, i32::MIN, 0xffff, 3, 0, 64)),
            ("huge palette", header(2, 2, 8, 0, u32::MAX, 16)),
            ("truncated pixels", header(4, 4, 32, 0, 0, 20)),
            ("truncated bitfields", header(4, 4, 32, 3, 0, 8)),
            ("header only", header(2, 2, 32, 0, 0, 0)),
            ("too large for the guard", header(20_000, 20_000, 32, 0, 0, 64)),
        ];
        for (name, dib) in cases {
            assert!(decode_dib(&dib).is_none(), "{name}");
        }
        let mut short_header = header(2, 2, 32, 0, 0, 16);
        short_header[0..4].copy_from_slice(&1000u32.to_le_bytes());
        assert!(decode_dib(&short_header).is_none(), "header size beyond the buffer");
        assert!(decode_dib(&[40, 0, 0]).is_none(), "shorter than a size field");
    }

    #[test]
    fn well_formed_24_bit_dib_still_decodes() {
        // 2x2, 24 bpp: rows padded to 8 bytes.
        let img = decode_dib(&header(2, 2, 24, 0, 0, 16)).unwrap();
        assert_eq!(img.dimensions(), (2, 2));
        assert_eq!(img.get_pixel(0, 0).0, [0, 0, 0, 255]);
    }

    /// The first 24 bytes of a PNG (signature + IHDR start) claiming `w`x`h`.
    fn png_header(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        b.extend_from_slice(&w.to_be_bytes());
        b.extend_from_slice(&h.to_be_bytes());
        b
    }

    #[test]
    fn oversized_image_header_is_judged_before_copying() {
        let huge_png = png_header(20_000, 20_000);
        let huge_dib = header(20_000, 20_000, 32, 0, 0, 0);
        for (b, dims) in [
            (&huge_png, imaging::png_dimensions(&huge_png)),
            (&huge_dib, imaging::dib_dimensions(&huge_dib)),
        ] {
            assert!(matches!(check_block(b, dims), ImageBlock::TooLarge));
        }
        // 8K passes the header check (the block is copied for decoding).
        let png_8k = png_header(7680, 4320);
        let dims = imaging::png_dimensions(&png_8k);
        assert!(matches!(check_block(&png_8k, dims), ImageBlock::Copied(b) if b == png_8k));
        assert!(matches!(check_block(b"junk", None), ImageBlock::Unreadable));
    }

    /// A DROPFILES header with `p_files` and `wide`, followed by `names`.
    fn drop_block(p_files: u32, wide: bool, names: &[u8]) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&p_files.to_le_bytes());
        b.extend_from_slice(&[0; 12]);
        b.extend_from_slice(&u32::from(wide).to_le_bytes());
        b.extend_from_slice(names);
        b
    }

    fn wide(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn drop_files_round_trip_keeps_spaces_and_non_ascii() {
        let paths: Vec<PathBuf> = [
            r"C:\My Docs\report 2026.pdf",
            r"D:\データ\写真 1.png",
            r"\\srv\share\a b\c.txt",
            r"C:\x 👍🏽\y.txt",
        ]
        .into_iter()
        .map(PathBuf::from)
        .collect();
        let bytes = super::super::write::drop_files_bytes(&paths);
        assert_eq!(parse_drop_files(&bytes), Some(paths));
    }

    #[test]
    fn ansi_drop_list_parses() {
        let b = drop_block(20, false, b"C:\\a.txt\0\0");
        assert_eq!(parse_drop_files(&b), Some(vec![PathBuf::from(r"C:\a.txt")]));
    }

    #[test]
    fn hostile_drop_lists() {
        let two = wide("C:\\a\0C:\\b\0\0");
        assert_eq!(parse_drop_files(&drop_block(20, true, &two)).map(|v| v.len()), Some(2), "well formed");
        let beyond = drop_block(20 + two.len() as u32 + 1, true, &two);
        assert_eq!(parse_drop_files(&beyond), None, "pFiles beyond the block");
        assert_eq!(parse_drop_files(&drop_block(u32::MAX, true, &two)), None, "pFiles far beyond");
        assert_eq!(parse_drop_files(&drop_block(8, true, &two)), None, "pFiles inside the header");
        assert_eq!(parse_drop_files(&drop_block(20, true, &[0, 0])), Some(vec![]), "empty list");
        assert_eq!(parse_drop_files(&drop_block(20, true, &[])), Some(vec![]), "no list at all");
        let unterminated = wide("C:\\a\0C:\\b");
        assert_eq!(
            parse_drop_files(&drop_block(20, true, &unterminated)),
            Some(vec![PathBuf::from(r"C:\a")]),
            "an unterminated last name is dropped"
        );
        let mut odd = wide("C:\\a\0");
        odd.push(b'x');
        assert_eq!(parse_drop_files(&drop_block(20, true, &odd)), Some(vec![PathBuf::from(r"C:\a")]), "odd byte");
        assert_eq!(parse_drop_files(&drop_block(20, false, b"C:\\a")), Some(vec![]), "unterminated ANSI name");
        let full = drop_block(20, true, &two);
        for len in 0..20 {
            assert_eq!(parse_drop_files(&full[..len]), None, "shorter than 20 bytes ({len})");
        }
        // Every truncation of a valid block parses without panicking.
        for len in 20..full.len() {
            assert!(parse_drop_files(&full[..len]).is_some_and(|v| v.len() <= 2), "{len}");
        }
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
