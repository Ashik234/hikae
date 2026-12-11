//! Writing to the clipboard (text, an image as "PNG" + CF_DIB, or files as CF_HDROP).

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use windows::Win32::Foundation::{E_INVALIDARG, GlobalFree, HANDLE, HWND, SetLastError, WIN32_ERROR};
use windows::Win32::System::DataExchange::{
    EmptyClipboard, GetClipboardOwner, GetClipboardSequenceNumber, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};

use super::formats::{CF_DIB, CF_HDROP, CF_UNICODETEXT, private_markers, registered};
use super::{ClipError, LAST_SELF_WRITE_SEQ, OpenGuard, lock_clipboard, lock_clipboard_pumping};
use crate::imaging;
use crate::model::Payload;

/// Puts `p` on the clipboard and returns the clipboard sequence number after the write.
/// An image whose PNG cannot be decoded (within the size limits) is rejected with
/// `E_INVALIDARG`.
pub fn write_payload(p: &Payload) -> Result<u32, ClipError> {
    let formats = payload_formats(p)?;
    let borrowed: Vec<(u32, &[u8])> = formats.iter().map(|(f, d)| (*f, d.as_slice())).collect();
    write_formats(&borrowed)
}

/// The clipboard formats and bytes [`write_payload`] writes for `p` (the paste queue renders
/// them later): text as CF_UNICODETEXT, an image as "PNG" plus CF_DIB, files as CF_HDROP
/// plus "Preferred DropEffect" = `DROPEFFECT_COPY` (as Explorer does for a copy, so a paste
/// copies rather than moves them).
pub(crate) fn payload_formats(p: &Payload) -> Result<Vec<(u32, Vec<u8>)>, ClipError> {
    Ok(match p {
        Payload::Text(s) => vec![(CF_UNICODETEXT, utf16z(s))],
        Payload::Image { png, .. } => vec![(registered().png, png.clone()), (CF_DIB, png_to_dib(png)?)],
        Payload::Files(paths) => vec![
            (CF_HDROP, drop_files_bytes(paths)),
            (registered().preferred_drop_effect, DROPEFFECT_COPY.to_le_bytes().to_vec()),
        ],
    })
}

/// Clipboard formats with their bytes, as [`payload_formats`] gives them.
pub(crate) type FormatList = Vec<(u32, Vec<u8>)>;

/// The paste queue's split of [`payload_formats`]: `(immediate, delayed)`. Immediate formats
/// are small flags set with their data when the item is armed: Explorer's shell views (the
/// desktop too) read "Preferred DropEffect" on every clipboard change to grey out cut
/// files, and a delayed one would be rendered without anyone pasting. Delayed formats are
/// the content, announced without data and rendered when an app pastes.
pub(crate) fn split_immediate(formats: FormatList) -> (FormatList, FormatList) {
    let effect = registered().preferred_drop_effect;
    formats.into_iter().partition(|(f, _)| effect != 0 && *f == effect)
}

/// Whether a render of `fmt` while `armed` is the queue's armed item means an app is
/// pasting it: for files only CF_HDROP (other readers ask for side formats), for text and
/// images any of their formats. A format that is not armed never counts.
pub(crate) fn counts_as_paste(fmt: u32, armed: &[(u32, Vec<u8>)]) -> bool {
    let has = |want: u32| armed.iter().any(|(f, _)| *f == want);
    has(fmt) && (!has(CF_HDROP) || fmt == CF_HDROP)
}

/// CF_DIB bytes for a stored PNG; `E_INVALIDARG` if it cannot be decoded (within the size
/// limits).
fn png_to_dib(png: &[u8]) -> Result<Vec<u8>, ClipError> {
    let invalid = || ClipError::from(windows::core::Error::from(E_INVALIDARG));
    let rgba = imaging::decode_png(png).ok_or_else(invalid)?;
    encode_dib(&rgba).ok_or_else(invalid)
}

pub fn write_text(s: &str) -> Result<u32, ClipError> {
    write_formats(&[(CF_UNICODETEXT, &utf16z(s))])
}

/// `s` as NUL-terminated UTF-16LE bytes (`CF_UNICODETEXT`).
fn utf16z(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// Whether a rewrite of the copy read at sequence `captured` may go ahead now that the
/// clipboard is at `current`: only if nothing was copied in between.
pub fn should_rewrite(captured: u32, current: u32) -> bool {
    captured == current
}

/// Replaces the clipboard text with `s` only if the clipboard still holds the copy read at
/// sequence `captured` (checked with the clipboard open, so no copy can slip in between).
/// `Ok(None)` = skipped, the clipboard changed.
pub fn write_text_if_unchanged(s: &str, captured: u32) -> Result<Option<u32>, ClipError> {
    write_formats_if(&[(CF_UNICODETEXT, &utf16z(s))], Some(captured))
}

/// Puts the file at `path` on the clipboard the way Explorer does for a copy (see
/// [`payload_formats`]).
pub fn write_file_drop(path: &Path) -> Result<u32, ClipError> {
    write_payload(&Payload::Files(vec![path.to_path_buf()]))
}

const DROPEFFECT_COPY: u32 = 1;

/// A DROPFILES header (`pFiles` = 20, no point, not non-client, wide) followed by each wide
/// path with its NUL, then the list's final NUL.
pub(super) fn drop_files_bytes(paths: &[PathBuf]) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    let mut b = Vec::new();
    b.extend_from_slice(&20u32.to_le_bytes()); // pFiles
    b.extend_from_slice(&[0; 12]); // pt.x, pt.y, fNC
    b.extend_from_slice(&1u32.to_le_bytes()); // fWide
    for path in paths {
        for unit in path.as_os_str().encode_wide().chain([0]) {
            b.extend_from_slice(&unit.to_le_bytes());
        }
    }
    b.extend_from_slice(&[0, 0]); // the list's final NUL
    if paths.is_empty() {
        b.extend_from_slice(&[0, 0]); // an empty list is a double NUL
    }
    b
}

/// Replaces the clipboard content with `formats` and records the resulting sequence
/// number in `LAST_SELF_WRITE_SEQ` so the watcher and the capture path ignore this change.
/// The sequence is recorded whenever the clipboard was emptied, also when a later step
/// fails: a half-written clipboard is still Hikae's own write.
fn write_formats(formats: &[(u32, &[u8])]) -> Result<u32, ClipError> {
    // An unconditional write is never skipped.
    write_formats_if(formats, None).map(Option::unwrap_or_default)
}

/// [`write_formats`], but with `expect_seq` set it writes only if the clipboard sequence,
/// read while the clipboard is open, still equals it; otherwise nothing changes and the
/// result is `Ok(None)`.
fn write_formats_if(formats: &[(u32, &[u8])], expect_seq: Option<u32>) -> Result<Option<u32>, ClipError> {
    // Held until the sequence is recorded: the watcher takes this lock before comparing,
    // so it cannot observe the new sequence before `LAST_SELF_WRITE_SEQ` holds it.
    let lock = lock_clipboard();
    let open = OpenGuard::open(&lock)?;
    if let Some(captured) = expect_seq {
        // SAFETY: plain Win32 query while the clipboard is open (opening does not change it).
        if !should_rewrite(captured, unsafe { GetClipboardSequenceNumber() }) {
            return Ok(None);
        }
    }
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
    let seq = if emptied { record_self_write() } else { 0 };
    written.map(|()| Some(seq))
}

/// Delayed rendering (the paste queue): empties the clipboard as `owner`, announces
/// `formats` without data and sets `immediate` (see [`split_immediate`]) and the
/// [`private_markers`] with data. With `only_if_owner`
/// nothing changes unless `owner` still owns the clipboard (checked with it open), and the
/// result is `Ok(None)`. `on_emptied` runs right after `EmptyClipboard`. Records the
/// sequence like [`write_formats`]. Call on `owner`'s thread: the waits for the in-process
/// lock and for `OpenClipboard` keep answering the messages sent to `owner`.
pub(crate) fn write_delayed(
    owner: HWND,
    formats: &[u32],
    immediate: &[(u32, &[u8])],
    only_if_owner: bool,
    on_emptied: impl FnOnce(),
) -> Result<Option<u32>, ClipError> {
    let lock = lock_clipboard_pumping();
    let open = OpenGuard::open_owned(&lock, owner)?;
    // SAFETY: plain Win32 query while the clipboard is open.
    if only_if_owner && unsafe { GetClipboardOwner() }.ok() != Some(owner) {
        return Ok(None);
    }
    let mut emptied = false;
    let written = (|| {
        // SAFETY: the clipboard is open on this thread (guard). This sends
        // WM_DESTROYCLIPBOARD to the previous owner (also `owner` itself).
        unsafe { EmptyClipboard()? };
        emptied = true;
        on_emptied();
        for &fmt in formats {
            announce(fmt)?;
        }
        for &(fmt, data) in immediate {
            set_data(fmt, data)?;
        }
        for (fmt, data) in private_markers() {
            set_data(fmt, &data)?;
        }
        Ok::<(), ClipError>(())
    })();
    drop(open);
    let seq = if emptied { record_self_write() } else { 0 };
    written.map(|()| Some(seq))
}

/// Announces `fmt` for delayed rendering (`SetClipboardData` with no data). That call
/// returns NULL on success too, so only a set last error means failure.
fn announce(fmt: u32) -> Result<(), ClipError> {
    // SAFETY: the clipboard is open on this thread (caller contract).
    unsafe {
        SetLastError(WIN32_ERROR(0));
        match SetClipboardData(fmt, None) {
            Err(e) if e.code().is_err() => Err(e.into()),
            _ => Ok(()),
        }
    }
}

/// Answers WM_RENDERFORMAT: hands `data` to the clipboard. The requesting app already has
/// the clipboard open, so this neither opens it nor takes the in-process lock (a Hikae
/// read may hold that lock while it waits for this very render).
pub(crate) fn render_delayed(fmt: u32, data: &[u8]) -> Result<(), ClipError> {
    set_data(fmt, data)
}

/// Answers WM_RENDERALLFORMATS (and ends a queue): opens the clipboard as `owner` and, if
/// it still owns it, renders `formats`. `Ok(false)` when another app owns the clipboard.
/// Call on `owner`'s thread (see [`write_delayed`]).
pub(crate) fn render_all_delayed(owner: HWND, formats: &[(u32, &[u8])]) -> Result<bool, ClipError> {
    let lock = lock_clipboard_pumping();
    let open = OpenGuard::open_owned(&lock, owner)?;
    // SAFETY: plain Win32 query while the clipboard is open.
    if unsafe { GetClipboardOwner() }.ok() != Some(owner) {
        return Ok(false);
    }
    let written = formats.iter().try_for_each(|&(fmt, data)| set_data(fmt, data));
    drop(open);
    if !formats.is_empty() {
        record_self_write();
    }
    written.map(|()| true)
}

/// Stores the current clipboard sequence as Hikae's own write. Call with the in-process
/// lock held, after closing the clipboard.
fn record_self_write() -> u32 {
    // SAFETY: plain Win32 query.
    let seq = unsafe { GetClipboardSequenceNumber() };
    LAST_SELF_WRITE_SEQ.store(seq, Ordering::SeqCst);
    seq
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
    fn rewrite_only_when_the_clipboard_is_unchanged() {
        assert!(should_rewrite(41, 41));
        assert!(!should_rewrite(41, 42), "a newer copy is kept");
        assert!(!should_rewrite(41, 40));
        assert!(!should_rewrite(u32::MAX, 0), "wrapped around");
    }

    #[test]
    fn drop_files_layout() {
        // The single path `write_file_drop` writes ("copy image as file").
        let b = drop_files_bytes(&[PathBuf::from(r"C:\t\a.png")]);
        assert_eq!(u32::from_le_bytes(b[0..4].try_into().unwrap()), 20); // pFiles
        assert_eq!(&b[4..16], &[0; 12]); // pt, fNC
        assert_eq!(u32::from_le_bytes(b[16..20].try_into().unwrap()), 1); // fWide
        assert_eq!(units(&b[20..]), r"C:\t\a.png".encode_utf16().chain([0, 0]).collect::<Vec<_>>());

        let two = drop_files_bytes(&[PathBuf::from(r"C:\a"), PathBuf::from(r"D:\b c")]);
        assert_eq!(&two[..20], &b[..20]);
        assert_eq!(units(&two[20..]), "C:\\a\0D:\\b c\0\0".encode_utf16().collect::<Vec<_>>());
        assert_eq!(units(&drop_files_bytes(&[])[20..]), [0, 0]);
    }

    fn units(b: &[u8]) -> Vec<u16> {
        b.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect()
    }

    /// The paste queue renders exactly these formats, so a file item pastes as files there.
    #[test]
    fn payload_formats_for_files_is_hdrop_plus_copy_effect() {
        let paths = vec![
            PathBuf::from(r"C:\My Docs\report 2026.pdf"),
            PathBuf::from(r"\\srv\share\a b\c.txt"),
            PathBuf::from("D:\\\u{65e5}\u{672c}\\\u{00e9}t\u{00e9}.txt"),
        ];
        let formats = payload_formats(&Payload::Files(paths.clone())).unwrap();
        let effect = registered().preferred_drop_effect;
        assert_ne!(effect, 0, "registered");
        assert_eq!(CF_HDROP, 15);
        assert_eq!(formats.len(), 2);
        assert_eq!(formats[0].0, CF_HDROP);
        assert_eq!(formats[1], (effect, vec![1, 0, 0, 0]), "DROPEFFECT_COPY");
        // The DROPFILES block reads back as the same paths, in order.
        assert_eq!(super::super::read::parse_drop_files(&formats[0].1), Some(paths));
    }

    #[test]
    fn payload_formats_for_text_is_unicode_text() {
        let text = payload_formats(&Payload::Text("ab".into())).unwrap();
        assert_eq!(text, [(CF_UNICODETEXT, vec![b'a', 0, b'b', 0, 0, 0])]);
    }

    #[test]
    fn payload_formats_for_an_image_is_png_plus_dib() {
        let img = image::RgbaImage::from_pixel(2, 1, image::Rgba([1, 2, 3, 255]));
        let mut png = std::io::Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let png = png.into_inner();
        let formats = payload_formats(&Payload::Image { png: png.clone(), width: 2, height: 1 }).unwrap();
        assert_eq!(formats.len(), 2);
        assert_eq!(formats[0], (registered().png, png));
        assert_eq!(formats[1].0, CF_DIB);
        assert_eq!(super::super::read::decode_dib(&formats[1].1).unwrap(), img);

        let broken = Payload::Image { png: vec![1, 2, 3], width: 1, height: 1 };
        assert!(payload_formats(&broken).is_err());
    }

    fn png_2x1() -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(2, 1, image::Rgba([1, 2, 3, 255]));
        let mut png = std::io::Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        png.into_inner()
    }

    fn ids(formats: &[(u32, Vec<u8>)]) -> Vec<u32> {
        formats.iter().map(|(f, _)| *f).collect()
    }

    /// The queue announces only the content: a file item's delayed set is CF_HDROP alone,
    /// and Preferred DropEffect goes on at once with its data.
    #[test]
    fn queue_delays_only_the_content_formats() {
        let paths = vec![PathBuf::from(r"C:\a b.txt")];
        let (immediate, delayed) = split_immediate(payload_formats(&Payload::Files(paths.clone())).unwrap());
        assert_eq!(ids(&delayed), [CF_HDROP]);
        assert_eq!(delayed[0].1, drop_files_bytes(&paths));
        assert_eq!(immediate, [(registered().preferred_drop_effect, vec![1, 0, 0, 0])]);

        let (immediate, delayed) = split_immediate(payload_formats(&Payload::Text("ab".into())).unwrap());
        assert!(immediate.is_empty());
        assert_eq!(ids(&delayed), [CF_UNICODETEXT]);

        let image = Payload::Image { png: png_2x1(), width: 2, height: 1 };
        let (immediate, delayed) = split_immediate(payload_formats(&image).unwrap());
        assert!(immediate.is_empty());
        assert_eq!(ids(&delayed), [registered().png, CF_DIB]);
    }

    #[test]
    fn only_a_content_render_counts_as_a_paste() {
        let effect = registered().preferred_drop_effect;
        let files = payload_formats(&Payload::Files(vec![PathBuf::from(r"C:\a.txt")])).unwrap();
        assert!(counts_as_paste(CF_HDROP, &files));
        assert!(!counts_as_paste(effect, &files), "a shell view checking for cut files");
        assert!(!counts_as_paste(CF_UNICODETEXT, &files), "not armed");

        let text = payload_formats(&Payload::Text("ab".into())).unwrap();
        assert!(counts_as_paste(CF_UNICODETEXT, &text));
        assert!(!counts_as_paste(CF_HDROP, &text));

        let image = payload_formats(&Payload::Image { png: png_2x1(), width: 2, height: 1 }).unwrap();
        assert!(counts_as_paste(registered().png, &image));
        assert!(counts_as_paste(CF_DIB, &image));
    }

    #[test]
    fn encoded_dib_decodes_back() {
        let mut img = image::RgbaImage::from_pixel(3, 2, image::Rgba([10, 20, 30, 255]));
        img.put_pixel(2, 0, image::Rgba([200, 0, 0, 64]));
        let back = super::super::read::decode_dib(&encode_dib(&img).unwrap()).unwrap();
        assert_eq!(back, img);
    }
}
