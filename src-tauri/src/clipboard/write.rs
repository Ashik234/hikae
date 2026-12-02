//! Writing to the clipboard (text, or image as "PNG" + CF_DIB).

use std::sync::atomic::Ordering;

use windows::Win32::Foundation::{E_INVALIDARG, GlobalFree, HANDLE};
use windows::Win32::System::DataExchange::{
    EmptyClipboard, GetClipboardSequenceNumber, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};

use super::formats::{CF_DIB, CF_UNICODETEXT, registered};
use super::{ClipError, LAST_SELF_WRITE_SEQ, OpenGuard, lock_clipboard};
use crate::imaging;
use crate::model::Payload;

/// Puts `p` on the clipboard and returns the clipboard sequence number after the write.
/// An image whose PNG cannot be decoded (within the size limits) is rejected with
/// `E_INVALIDARG`.
pub fn write_payload(p: &Payload) -> Result<u32, ClipError> {
    match p {
        Payload::Text(s) => write_text(s),
        Payload::Image { png, .. } => {
            let invalid = || ClipError::from(windows::core::Error::from(E_INVALIDARG));
            let rgba = imaging::decode_png(png).ok_or_else(invalid)?;
            let dib = encode_dib(&rgba).ok_or_else(invalid)?;
            write_formats(&[(registered().png, png), (CF_DIB, &dib)])
        }
    }
}

pub fn write_text(s: &str) -> Result<u32, ClipError> {
    let utf16: Vec<u8> = s
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    write_formats(&[(CF_UNICODETEXT, &utf16)])
}

/// Replaces the clipboard content with `formats` and records the resulting sequence
/// number in `LAST_SELF_WRITE_SEQ` so the watcher and the capture path ignore this change.
/// The sequence is recorded whenever the clipboard was emptied, also when a later step
/// fails: a half-written clipboard is still Hikae's own write.
fn write_formats(formats: &[(u32, &[u8])]) -> Result<u32, ClipError> {
    // Held until the sequence is recorded: the watcher takes this lock before comparing,
    // so it cannot observe the new sequence before `LAST_SELF_WRITE_SEQ` holds it.
    let lock = lock_clipboard();
    let open = OpenGuard::open(&lock)?;
    let mut emptied = false;
    let written = (|| {
        // SAFETY: the clipboard is open on this thread (guard).
        unsafe { EmptyClipboard()? };
        emptied = true;
        for &(fmt, data) in formats {
            set_data(fmt, data)?;
        }
        Ok::<(), ClipError>(())
    })();
    drop(open); // CloseClipboard (the sequence number changes again on close)
    // Not recorded when nothing changed: the current number may then belong to another
    // app's copy that the watcher has not handled yet.
    let seq = if emptied {
        // SAFETY: plain Win32 query.
        let seq = unsafe { GetClipboardSequenceNumber() };
        LAST_SELF_WRITE_SEQ.store(seq, Ordering::SeqCst);
        seq
    } else {
        0
    };
    written.map(|()| seq)
}

/// Copies `data` into a movable global block and hands it to the clipboard.
fn set_data(fmt: u32, data: &[u8]) -> Result<(), ClipError> {
    // SAFETY: the block is `data.len()` bytes; on success the system owns it, on failure
    // we free it.
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, data.len())?;
        let p = GlobalLock(h) as *mut u8;
        if p.is_null() {
            let err = windows::core::Error::from_thread();
            let _ = GlobalFree(Some(h));
            return Err(err.into());
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
        let _ = GlobalUnlock(h);
        if let Err(e) = SetClipboardData(fmt, Some(HANDLE(h.0))) {
            let _ = GlobalFree(Some(h));
            return Err(e.into());
        }
    }
    Ok(())
}

/// Packed 32-bit bottom-up BI_RGB DIB (BITMAPINFOHEADER + BGRA pixels). `None` if the
/// size does not fit the header fields.
fn encode_dib(img: &image::RgbaImage) -> Option<Vec<u8>> {
    let (w, h) = img.dimensions();
    let pixels = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    let mut d = Vec::with_capacity(pixels.checked_add(40)?);
    d.extend_from_slice(&40u32.to_le_bytes()); // biSize
    d.extend_from_slice(&i32::try_from(w).ok()?.to_le_bytes()); // biWidth
    d.extend_from_slice(&i32::try_from(h).ok()?.to_le_bytes()); // biHeight (> 0: bottom-up)
    d.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    d.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    d.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    d.extend_from_slice(&u32::try_from(pixels).ok()?.to_le_bytes()); // biSizeImage
    d.extend_from_slice(&[0; 16]); // resolution, colors used/important
    for y in (0..h).rev() {
        for x in 0..w {
            let [r, g, b, a] = img.get_pixel(x, y).0;
            d.extend_from_slice(&[b, g, r, a]);
        }
    }
    Some(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Overwrites the clipboard, so ignored like the other clipboard tests.
    #[test]
    #[ignore]
    fn partial_write_still_records_the_sequence() {
        // Format 0 is invalid: EmptyClipboard succeeds, SetClipboardData fails.
        LAST_SELF_WRITE_SEQ.store(0, Ordering::SeqCst);
        assert!(write_formats(&[(CF_UNICODETEXT, &[b'x', 0, 0, 0]), (0, &[1, 2, 3])]).is_err());
        // SAFETY: plain Win32 query.
        let now = unsafe { GetClipboardSequenceNumber() };
        assert_eq!(LAST_SELF_WRITE_SEQ.load(Ordering::SeqCst), now);
    }

    #[test]
    fn encoded_dib_decodes_back() {
        let mut img = image::RgbaImage::from_pixel(3, 2, image::Rgba([10, 20, 30, 255]));
        img.put_pixel(2, 0, image::Rgba([200, 0, 0, 64]));
        let back = super::super::read::decode_dib(&encode_dib(&img).unwrap()).unwrap();
        assert_eq!(back, img);
    }
}
